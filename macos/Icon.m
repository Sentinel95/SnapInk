#import <AppKit/AppKit.h>

// Draw the same capture corners and diagonal stroke as the Windows icon.
int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc!=2) return 1;
        NSString *folder=[NSString stringWithUTF8String:argv[1]];
        for (int size=16;size<=512;size*=2) {
            if (size==64) continue;
            for (int scale=1;scale<=2;scale++) {
                int n=size*scale;
                NSBitmapImageRep *rep=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:n pixelsHigh:n bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
                [NSGraphicsContext saveGraphicsState];
                NSGraphicsContext.currentContext=[NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
                CGContextRef g=NSGraphicsContext.currentContext.CGContext;
                CGContextClearRect(g,CGRectMake(0,0,n,n));
                CGContextScaleCTM(g,n/40.0,n/40.0);
                [[NSColor colorWithWhite:0.07 alpha:1] setFill];
                [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(4,4,32,32) xRadius:7 yRadius:7] fill];
                CGContextSetRGBStrokeColor(g,1,1,1,1);
                CGContextSetLineWidth(g,2.5);
                CGContextSetLineJoin(g,kCGLineJoinRound);
                for (int x=-1;x<=1;x+=2) for (int y=-1;y<=1;y+=2) {
                    CGContextMoveToPoint(g,20+3*x,20+9*y);
                    CGContextAddLineToPoint(g,20+9*x,20+9*y);
                    CGContextAddLineToPoint(g,20+9*x,20+3*y);
                }
                CGContextMoveToPoint(g,15,15);
                CGContextAddLineToPoint(g,25,25);
                CGContextStrokePath(g);
                [NSGraphicsContext restoreGraphicsState];
                NSString *name=[NSString stringWithFormat:@"icon_%dx%d%@.png",size,size,scale==2 ? @"@2x":@""];
                NSData *data=[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                if (![data writeToFile:[folder stringByAppendingPathComponent:name] atomically:YES]) return 2;
            }
        }
    }
    return 0;
}
