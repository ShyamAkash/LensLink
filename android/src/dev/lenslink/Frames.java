package dev.lenslink;

import android.graphics.*;
import android.media.Image;
import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;

// Convert a strided camera image once, then share the encoded bytes with every viewer.
final class Frames {
    private byte[] pixels;
    private final ByteArrayOutputStream jpeg = new ByteArrayOutputStream(180000);

    static void plane(ByteBuffer src, int rowStride, int stride, int w, int h,
                      int rotation, byte[] dest, int offset, int step) {
        int origin = src.position();
        for (int y = 0; y < h; y++) {
            int start, delta;
            switch (rotation) {
                case 90: start = h-1-y; delta = h; break;
                case 180: start = (h-y)*w-1; delta = -1; break;
                case 270: start = (w-1)*h+y; delta = -h; break;
                default: start = y*w; delta = 1;
            }
            int pos = origin + y*rowStride;
            int target = offset + start*step;
            if (delta == 1 && stride == 1 && step == 1) {
                src.position(pos);
                src.get(dest, target, w);
            } else {
                for (int x = 0; x < w; x++, target += delta*step)
                    dest[target] = src.get(pos + x*stride);
            }
        }
    }

    static int[] crop(int w, int h, String ratio) {
        int a = 16, b = 9;
        if (ratio.equals("4:3")) { a = 4; b = 3; }
        if (ratio.equals("1:1")) { a = b = 1; }
        int unit = Math.min(w/a, h/b) & ~1;
        int width = unit*a, height = unit*b;
        return new int[]{((w-width)/2)&~1, ((h-height)/2)&~1, width, height};
    }

    byte[] encode(Image image, int rotation, String ratio) {
        int w = image.getWidth(), h = image.getHeight();
        if (pixels == null || pixels.length != w*h*3/2) pixels = new byte[w*h*3/2];
        Image.Plane[] planes = image.getPlanes();
        for (int i = 0; i < 3; i++) {
            Image.Plane p = planes[i];
            int scale = i == 0 ? 1 : 2;
            plane(p.getBuffer(), p.getRowStride(), p.getPixelStride(), w/scale, h/scale,
                rotation, pixels, i == 0 ? 0 : w*h + (2-i), scale);
        }
        int[] box = crop(w, h, ratio);
        if (rotation % 180 != 0) {
            int tmp = w; w = h; h = tmp;
            box = new int[]{box[1], box[0], box[3], box[2]};
        }
        jpeg.reset();
        YuvImage yuv = new YuvImage(pixels, ImageFormat.NV21, w, h, null);
        Rect rect = new Rect(box[0], box[1], box[0]+box[2], box[1]+box[3]);
        if (!yuv.compressToJpeg(rect, 76, jpeg)) throw new IllegalStateException("JPEG encoding failed");
        return jpeg.toByteArray();
    }
}
