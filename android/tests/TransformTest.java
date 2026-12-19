package dev.lenslink;

import java.nio.ByteBuffer;
import java.util.Arrays;

// Standalone JVM test. Use an asymmetric crop with padding and a nonzero buffer position.
public final class TransformTest {
    private static void check(int degrees, boolean horizontal, boolean vertical, int stride, int step) {
        Transform t = new Transform(degrees, horizontal, vertical);
        int w = 6, h = 4, left = 2, top = 2, pitch = (w+left)*stride + 5;
        int width = degrees % 180 == 0 ? w : h, height = w*h/width;
        if ((t.transpose ? h : w) != width) throw new AssertionError("Wrong shape");
        ByteBuffer src = ByteBuffer.allocateDirect(3 + pitch*(top+h));
        src.position(3);
        byte[] actual = new byte[7 + w*h*step], expected = new byte[actual.length];
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                byte value = (byte)(1 + x + y*w);
                src.put(3 + pitch*(y+top) + stride*(left+x), value);
                int u = x, v = y;
                switch (degrees) {
                    case 90: u = h-1-y; v = x; break;
                    case 180: u = w-1-x; v = h-1-y; break;
                    case 270: u = y; v = w-1-x; break;
                }
                if (horizontal) u = width-1-u;
                if (vertical) v = height-1-v;
                expected[7 + (u + v*width)*step] = value;
                double[] tap = t.sourcePoint((u+.5)/width, (v+.5)/height);
                if (Math.abs(tap[0]*w-x-.5) > 1e-8 || Math.abs(tap[1]*h-y-.5) > 1e-8)
                    throw new AssertionError("Focus missed the original pixel");
            }
        }
        t.plane(src, pitch, stride, left, top, w, h, actual, 7, step);
        if (!Arrays.equals(expected, actual))
            throw new AssertionError("Bad plane at " + degrees + " H=" + horizontal + " V=" + vertical);
    }

    public static void main(String[] args) {
        for (int angle = 0; angle < 360; angle += 90) {
            for (int flips = 0; flips < 4; flips++) {
                boolean horizontal = (flips & 1) != 0, vertical = (flips & 2) != 0;
                check(angle, horizontal, vertical, 1, 1); // Luma
                check(angle, horizontal, vertical, 1, 2); // Planar chroma
                check(angle, horizontal, vertical, 2, 2); // Interleaved chroma
            }
        }
        System.out.println("All 16 rotation and flip combinations passed for pixels and focus.");
    }
}
