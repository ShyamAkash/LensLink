package dev.lenslink;

import java.nio.ByteBuffer;

// Rotate clockwise, then mirror along the displayed axes. The same mapping
// handles luma, subsampled chroma and taps on the finished picture.
final class Transform {
    final boolean transpose;
    private final boolean reverseX, reverseY;

    Transform(int degrees, boolean horizontal, boolean vertical) {
        transpose = degrees == 90 || degrees == 270;
        reverseX = (degrees == 90 || degrees == 180) ^ horizontal;
        reverseY = (degrees == 180 || degrees == 270) ^ vertical;
    }

    double[] sourcePoint(double x, double y) {
        if (reverseX) x = 1 - x;
        if (reverseY) y = 1 - y;
        return transpose ? new double[]{y, x} : new double[]{x, y};
    }

    void plane(ByteBuffer src, int rowStride, int stride, int left, int top, int w, int h,
               byte[] dest, int offset, int step) {
        int origin = src.position() + top * rowStride + left * stride;
        int width = transpose ? h : w, height = transpose ? w : h;
        int first = offset + step * ((reverseX ? width-1 : 0) + (reverseY ? (height-1)*width : 0));
        int dx = reverseX ? -step : step;
        int dy = reverseY ? -width*step : width*step;
        int row = transpose ? dx : dy, column = transpose ? dy : dx;
        for (int y = 0; y < h; y++) {
            int pos = origin + y*rowStride;
            int target = first + y*row;
            if (column == 1 && stride == 1) {
                src.position(pos);
                src.get(dest, target, w);
            } else {
                for (int x = 0; x < w; x++, target += column)
                    dest[target] = src.get(pos + x*stride);
            }
        }
    }
}
