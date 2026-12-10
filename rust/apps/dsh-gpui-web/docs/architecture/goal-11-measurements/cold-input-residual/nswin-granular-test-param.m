#import <Cocoa/Cocoa.h>
#import <mach/mach_time.h>
static long long ms(){static mach_timebase_info_data_t i; if(!i.denom) mach_timebase_info(&i); return mach_absolute_time()*i.numer/i.denom/1000000;}
int main(int argc,char**argv){
 int reorder=argc>1 && argv[1][0]=='r';
 int defer_yes=argc>1 && argv[1][0]=='d';
 long long t0=ms();
 NSApplication *app=[NSApplication sharedApplication];
 long long t1=ms();
 [app finishLaunching];
 long long t2=ms();
 NSRect r=NSMakeRect(100,100,1280,800);
 NSWindow *w=[[NSWindow alloc] initWithContentRect:r styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskFullSizeContentView backing:NSBackingStoreBuffered defer:defer_yes];
 long long t3=ms();
 [w registerForDraggedTypes:@[NSFilenamesPboardType]];
 [w setReleasedWhenClosed:NO];
 NSView *cv=[w contentView];
 NSView *v=[[NSView alloc] initWithFrame:[cv bounds]];
 [v setAutoresizingMask:NSViewWidthSizable|NSViewHeightSizable];
 [v setWantsBestResolutionOpenGLSurface:YES];
 [v setWantsLayer:YES];
 [cv addSubview:v];
 [w makeFirstResponder:v];
 [w setTitlebarAppearsTransparent:YES];
 [w setTitleVisibility:NSWindowTitleHidden];
 [w setAcceptsMouseMovedEvents:YES];
 long long t4=ms();
 if(reorder) [w setFrameTopLeftPoint:r.origin];
 long long t5=ms();
 [w makeKeyAndOrderFront:nil];
 long long t6=ms();
 if(!reorder) [w setFrameTopLeftPoint:r.origin];
 long long t7=ms();
 printf("app=%lld finish=%lld create=%lld view=%lld prepos=%lld front=%lld postpos=%lld total=%lld\n",t1-t0,t2-t1,t3-t2,t4-t3,t5-t4,t6-t5,t7-t6,t7-t0);
 return 0;
}
