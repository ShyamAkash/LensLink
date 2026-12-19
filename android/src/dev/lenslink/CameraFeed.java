package dev.lenslink;

import android.graphics.*;
import android.hardware.camera2.*;
import android.hardware.camera2.params.*;
import android.media.*;
import android.os.*;
import android.util.Size;
import org.json.*;
import java.util.*;
import java.util.concurrent.*;
import static android.hardware.camera2.CameraCharacteristics.*;
import static android.hardware.camera2.CaptureRequest.*;

final class CameraFeed implements Lantern.Feed {
    private final MainActivity activity;
    private final CameraManager manager;
    private final HandlerThread worker = new HandlerThread("Camera controls");
    private final Handler handler;
    private final LinkedHashMap<String, Lens> lenses = new LinkedHashMap<>();
    private final Frames frames = new Frames();
    private CameraDevice device;
    private CameraCaptureSession session;
    private ImageReader reader;
    private Lens lens;
    private int generation;
    private String ratio = "16:9", status = "Starting";
    private boolean torch, flipHorizontal, flipVertical;
    private int rotation;
    private float zoom = 1;
    private double[] point;
    private byte[] latest;
    private volatile boolean closed;
    private long lastFrame;

    private static final class Lens {
        final String id, name;
        final int degrees;
        final boolean flash, front, af, regions;
        final int autoMode;
        final Rect sensor;
        final float max;
        final Size size;

        Lens(String id, CameraCharacteristics c) {
            this.id = id;
            front = c.get(LENS_FACING) == LENS_FACING_FRONT;
            name = (front ? "Front" : "Rear") + "  " + id;
            degrees = c.get(SENSOR_ORIENTATION);
            sensor = c.get(SENSOR_INFO_ACTIVE_ARRAY_SIZE);
            flash = Boolean.TRUE.equals(c.get(FLASH_INFO_AVAILABLE));
            max = c.get(SCALER_AVAILABLE_MAX_DIGITAL_ZOOM);
            List<Integer> modes = new ArrayList<>();
            for (int mode : c.get(CONTROL_AF_AVAILABLE_MODES)) modes.add(mode);
            af = modes.contains(CONTROL_AF_MODE_AUTO);
            regions = af && c.get(CONTROL_MAX_REGIONS_AF) > 0;
            autoMode = modes.contains(CONTROL_AF_MODE_CONTINUOUS_VIDEO) ? CONTROL_AF_MODE_CONTINUOUS_VIDEO :
                    modes.contains(CONTROL_AF_MODE_CONTINUOUS_PICTURE) ? CONTROL_AF_MODE_CONTINUOUS_PICTURE :
                    af ? CONTROL_AF_MODE_AUTO : CONTROL_AF_MODE_OFF;
            Size[] sizes = c.get(SCALER_STREAM_CONFIGURATION_MAP).getOutputSizes(ImageFormat.YUV_420_888);
            size = Collections.min(Arrays.asList(sizes), Comparator.comparingInt(s ->
                Math.abs(s.getWidth()-1280) + Math.abs(s.getHeight()-720)));
        }

        JSONObject describe() throws JSONException {
            return new JSONObject().put("id", id).put("name", name).put("torch", flash)
                .put("autofocus", af).put("pointFocus", regions).put("maxZoom", max)
                .put("width", size.getWidth()).put("height", size.getHeight());
        }
    }

    CameraFeed(MainActivity a) throws Exception {
        activity = a;
        manager = a.getSystemService(CameraManager.class);
        for (String id : manager.getCameraIdList()) {
            CameraCharacteristics c = manager.getCameraCharacteristics(id);
            StreamConfigurationMap formats = c.get(SCALER_STREAM_CONFIGURATION_MAP);
            if (formats == null || formats.getOutputSizes(ImageFormat.YUV_420_888) == null) continue;
            Lens next = new Lens(id, c);
            lenses.put(id, next);
            if (lens == null || (lens.front && !next.front)) lens = next;
        }
        if (lens == null) throw new IllegalStateException("No compatible camera");
        worker.start();
        handler = new Handler(worker.getLooper());
    }

    void start() { handler.post(this::open); }

    private void release() {
        generation++;
        if (session != null) session.close();
        if (device != null) device.close();
        if (reader != null) reader.close();
        session = null;
        device = null;
        reader = null;
        synchronized (this) { latest = null; notifyAll(); }
    }

    private void fail(int version, String reason) {
        if (version == generation) {
            release();
            status = reason + ". Restart the camera.";
        }
    }

    private Transform transform() {
        int screen = activity.getWindowManager().getDefaultDisplay().getRotation()*90;
        int degrees = (360 + lens.degrees + (lens.front ? screen : -screen) + rotation) % 360;
        return new Transform(degrees, flipHorizontal, flipVertical);
    }

    private void open() {
        release();
        if (closed) return;
        final int version = generation;
        status = "Starting";
        try {
            reader = ImageReader.newInstance(lens.size.getWidth(), lens.size.getHeight(),
                    ImageFormat.YUV_420_888, 3);
            reader.setOnImageAvailableListener(source -> {
                if (version != generation || closed) return;
                try (Image image = source.acquireLatestImage()) {
                    if (image == null || SystemClock.elapsedRealtime()-lastFrame < 29) return;
                    lastFrame = SystemClock.elapsedRealtime();
                    byte[] frame = frames.encode(image, transform(), ratio);
                    synchronized (CameraFeed.this) { latest = frame; CameraFeed.this.notifyAll(); }
                    status = "Live";
                } catch (RuntimeException e) { fail(version, "Frame error"); }
            }, handler);
            manager.openCamera(lens.id, new CameraDevice.StateCallback() {
                public void onOpened(CameraDevice cam) {
                    if (version != generation || closed) { cam.close(); return; }
                    device = cam;
                    try {
                        cam.createCaptureSession(Collections.singletonList(reader.getSurface()),
                            new CameraCaptureSession.StateCallback() {
                                public void onConfigured(CameraCaptureSession ready) {
                                    if (version != generation || closed) { ready.close(); return; }
                                    session = ready;
                                    try { apply(); }
                                    catch (Exception e) { fail(version, "Cannot start capture"); }
                                }
                                public void onConfigureFailed(CameraCaptureSession failed) {
                                    fail(version, "Unsupported capture format");
                                }
                            }, handler);
                    } catch (Exception e) { fail(version, "Cannot configure camera"); }
                }
                public void onDisconnected(CameraDevice cam) { cam.close(); fail(version, "Disconnected"); }
                public void onError(CameraDevice cam, int error) { cam.close(); fail(version, "Camera error " + error); }
            }, handler);
        } catch (Exception e) { fail(version, "Camera unavailable"); }
    }

    private Rect zoomRect() {
        Rect r = lens.sensor;
        int w = (int)(r.width()/zoom), h = (int)(r.height()/zoom);
        int x = r.centerX()-w/2, y = r.centerY()-h/2;
        return new Rect(x,y,x+w,y+h);
    }

    private MeteringRectangle focusRect(Rect crop) {
        double x = point[0], y = point[1];
        int w = lens.size.getWidth(), h = lens.size.getHeight();
        int[] box = Frames.crop(w,h,ratio);
        double scale = Math.min((double)crop.width()/w, (double)crop.height()/h);
        int cx = crop.centerX() + (int)((box[0]+x*box[2]-w/2)*scale);
        int cy = crop.centerY() + (int)((box[1]+y*box[3]-h/2)*scale);
        int side = Math.max(1, Math.min(crop.width(),crop.height())/8);
        return new MeteringRectangle(Math.max(crop.left, Math.min(crop.right-side, cx-side/2)),
            Math.max(crop.top, Math.min(crop.bottom-side, cy-side/2)), side, side, 1000);
    }

    private void apply() throws CameraAccessException {
        if (session == null) return;
        CaptureRequest.Builder b = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
        b.addTarget(reader.getSurface());
        Rect crop = zoomRect();
        b.set(SCALER_CROP_REGION, crop);
        if (lens.flash) b.set(FLASH_MODE, torch ? FLASH_MODE_TORCH : FLASH_MODE_OFF);
        int mode = point == null ? lens.autoMode : CONTROL_AF_MODE_AUTO;
        b.set(CONTROL_AF_MODE, mode);
        if (point != null && lens.regions)
            b.set(CONTROL_AF_REGIONS, new MeteringRectangle[]{focusRect(crop)});
        if (lens.af) {
            b.set(CONTROL_AF_TRIGGER, CONTROL_AF_TRIGGER_CANCEL);
            session.capture(b.build(), null, handler);
        }
        b.set(CONTROL_AF_TRIGGER, CONTROL_AF_TRIGGER_IDLE);
        session.setRepeatingRequest(b.build(), null, handler);
        if (mode == CONTROL_AF_MODE_AUTO) {
            b.set(CONTROL_AF_TRIGGER, CONTROL_AF_TRIGGER_START);
            session.capture(b.build(), null, handler);
        }
    }

    private static boolean flip(JSONObject p, String name, boolean current) throws JSONException {
        if (!p.has(name)) return current;
        Object value = p.get(name);
        if (!(value instanceof Boolean)) throw new JSONException(name + " must be a boolean");
        return (Boolean)value;
    }

    private String handle(String route, String body) throws Exception {
        if (closed) throw new IllegalStateException("Camera stopped");
        if (route.equals("GET /v1/cameras")) {
            JSONArray array = new JSONArray();
            for (Lens c : lenses.values()) array.put(c.describe());
            return array.toString();
        }
        if (!body.isEmpty()) {
            JSONObject p = new JSONObject(body);
            boolean focus = route.equals("POST /v1/focus");
            List<String> keys = focus ? Arrays.asList("x","y") :
                    Arrays.asList("camera","zoom","torch","aspect","focus",
                                  "rotation","flipHorizontal","flipVertical");
            Iterator<String> fields = p.keys();
            while (fields.hasNext()) if (!keys.contains(fields.next())) throw new Exception("Unknown control");
            Lens next = p.has("camera") ? lenses.get(p.getString("camera")) : lens;
            if (next == null) throw new Exception("Unknown camera");
            boolean change = next != lens;
            boolean light = p.has("torch") ? p.getBoolean("torch") : !change && torch;
            if (light && !next.flash) throw new Exception("Torch unavailable");
            double z = p.has("zoom") ? p.getDouble("zoom") : change ? 1 : zoom;
            if (!(z >= 1 && z <= next.max)) throw new Exception("Zoom out of range");
            String aspect = p.has("aspect") ? p.getString("aspect") : ratio;
            if (!Arrays.asList("16:9","4:3","1:1").contains(aspect)) throw new Exception("Unsupported aspect");
            if (p.has("focus") && !"auto".equals(p.getString("focus"))) throw new Exception("Use auto focus");
            int angle = rotation;
            if (p.has("rotation")) {
                Object value = p.get("rotation");
                if (!(value instanceof Number) || !Arrays.asList(0.0, 90.0, 180.0, 270.0).contains(p.getDouble("rotation")))
                    throw new JSONException("Rotation must be 0, 90, 180 or 270 degrees");
                angle = p.getInt("rotation");
            }
            boolean horizontal = flip(p, "flipHorizontal", flipHorizontal);
            boolean vertical = flip(p, "flipVertical", flipVertical);
            double[] target = change || p.has("focus") ? null : point;
            if (focus) {
                double x = p.getDouble("x"), y = p.getDouble("y");
                if (!(x >= 0 && x <= 1 && y >= 0 && y <= 1)) throw new Exception("Invalid focus point");
                if (!next.af) throw new Exception("Fixed focus camera");
                // Save the point in the original crop so later flips keep the same subject.
                target = transform().sourcePoint(x, y);
            }
            boolean captureChanged = light != torch || (float)z != zoom || focus || p.has("focus")
                    || (!aspect.equals(ratio) && target != null);
            if (rotation != angle || flipHorizontal != horizontal || flipVertical != vertical || !aspect.equals(ratio)) {
                synchronized (this) { latest = null; }
            }
            rotation = angle;
            flipHorizontal = horizontal;
            flipVertical = vertical;
            lens = next;
            torch = light;
            zoom = (float)z;
            ratio = aspect;
            point = target;
            if (change) open();
            else if (captureChanged) {
                try { apply(); }
                catch (Exception e) { fail(generation, "Capture failed"); throw e; }
            }
        }
        return new JSONObject().put("camera", lens.id).put("torch", torch).put("zoom", zoom)
            .put("rotation", rotation).put("flipHorizontal", flipHorizontal).put("flipVertical", flipVertical)
            .put("aspect", ratio).put("focus", point == null ? "auto" : lens.regions ? "point" : "center")
            .put("status", status).toString();
    }

    public String command(String route, String body) throws Exception {
        FutureTask<String> request = new FutureTask<>(() -> handle(route, body));
        if (!handler.post(request)) throw new Exception("Camera stopped");
        try { return request.get(3, TimeUnit.SECONDS); }
        catch (ExecutionException e) { throw new Exception(e.getCause().getMessage()); }
        catch (TimeoutException e) { request.cancel(false); throw new Exception("Camera busy"); }
    }

    public synchronized byte[] next(byte[] previous) throws InterruptedException {
        long until = SystemClock.elapsedRealtime()+4000;
        while (!closed && (latest == null || latest == previous)) {
            long left = until-SystemClock.elapsedRealtime();
            if (left <= 0) return null;
            wait(left);
        }
        return closed ? null : latest;
    }

    void close() {
        closed = true;
        handler.post(() -> { release(); worker.quitSafely(); });
    }
}
