package dev.lenslink;

import android.graphics.*;
import android.media.Image;
import java.io.ByteArrayOutputStream;

// Convert a strided camera image once, then share the encoded bytes with every viewer.
final class Frames {
    private byte[] pixels;
    private final ByteArrayOutputStream jpeg = new ByteArrayOutputStream(180000);

    static int[] crop(int w, int h, String ratio) {
        int a = 16, b = 9;
        if (ratio.equals("4:3")) { a = 4; b = 3; }
        if (ratio.equals("1:1")) { a = b = 1; }
        int unit = Math.min(w/a, h/b) & ~1;
        int width = unit*a, height = unit*b;
        return new int[]{((w-width)/2)&~1, ((h-height)/2)&~1, width, height};
    }

    byte[] encode(Image image, Transform transform, String ratio) {
        int[] box = crop(image.getWidth(), image.getHeight(), ratio);
        int w = box[2], h = box[3];
        if (pixels == null || pixels.length != w*h*3/2) pixels = new byte[w*h*3/2];
        Image.Plane[] planes = image.getPlanes();
        for (int i = 0; i < 3; i++) {
            Image.Plane p = planes[i];
            int scale = i == 0 ? 1 : 2;
            transform.plane(p.getBuffer(), p.getRowStride(), p.getPixelStride(),
                box[0]/scale, box[1]/scale, w/scale, h/scale,
                pixels, i == 0 ? 0 : w*h + (2-i), scale);
        }
        int width = transform.transpose ? h : w, height = transform.transpose ? w : h;
        jpeg.reset();
        YuvImage yuv = new YuvImage(pixels, ImageFormat.NV21, width, height, null);
        Rect rect = new Rect(0, 0, width, height);
        if (!yuv.compressToJpeg(rect, 76, jpeg)) throw new IllegalStateException("JPEG encoding failed");
        return jpeg.toByteArray();
    }
}
