#import <UIKit/UIKit.h>
#include "entry.h"

@interface HilenApp : UIResponder <UIApplicationDelegate>
@property(nonatomic, strong) UIWindow *window;
@end

@implementation HilenApp
- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)options {
    UIViewController *screen = [UIViewController new];
    screen.title = NSBundle.mainBundle.infoDictionary[@"CFBundleName"];
    UITextView *output = [UITextView new];
    output.editable = NO;
    output.backgroundColor = UIColor.systemBackgroundColor;
    output.textColor = UIColor.labelColor;
    output.font = [UIFontMetrics.defaultMetrics scaledFontForFont:[UIFont monospacedSystemFontOfSize:15 weight:UIFontWeightRegular]];
    output.adjustsFontForContentSizeCategory = YES;
    output.textContainerInset = UIEdgeInsetsMake(16, 16, 16, 16);
    output.text = @"Running...";
    screen.view = output;
    self.window = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
    self.window.rootViewController = [[UINavigationController alloc] initWithRootViewController:screen];
    [self.window makeKeyAndVisible];
    NSString *folder = NSSearchPathForDirectoriesInDomains(NSDocumentDirectory, NSUserDomainMask, YES).firstObject;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        int code = hilen_mobile_run(folder.fileSystemRepresentation, 0, getenv("HILEN_LISTS") != NULL);
        NSMutableString *text = [NSMutableString string];
        for (NSString *name in @[@"output.txt", @"errors.txt"]) {
            NSString *file = [folder stringByAppendingPathComponent:name];
            NSString *content = [NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil];
            if (content) [text appendString:content];
        }
        [text appendFormat:@"\nExit code %d", code];
        dispatch_async(dispatch_get_main_queue(), ^{ output.text = text; });
    });
    return YES;
}
@end

int main(int argc, char **argv) {
    @autoreleasepool {
        return UIApplicationMain(argc, argv, nil, NSStringFromClass(HilenApp.class));
    }
}
