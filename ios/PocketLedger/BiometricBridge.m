#import <Foundation/Foundation.h>
#import <LocalAuthentication/LocalAuthentication.h>
#include <string.h>

int pocketledger_ios_biometric_available(void) {
    LAContext *ctx = [[LAContext alloc] init];
    NSError *err = nil;
    BOOL ok = [ctx canEvaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics error:&err];
    return ok ? 1 : 0;
}

int pocketledger_ios_authenticate(const char *reason_utf8, char *err_buf, int err_buf_len) {
    LAContext *ctx = [[LAContext alloc] init];
    ctx.localizedFallbackTitle = @"Use PIN";
    NSError *canErr = nil;
    if (![ctx canEvaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics error:&canErr]) {
        if (err_buf != NULL && err_buf_len > 0) {
            const char *msg = canErr ? canErr.localizedDescription.UTF8String : "Biometric unlock unavailable";
            strlcpy(err_buf, msg ? msg : "Biometric unlock unavailable", (size_t)err_buf_len);
        }
        return 0;
    }

    NSString *reason = reason_utf8 ? [NSString stringWithUTF8String:reason_utf8] : @"Unlock PocketLedger";
    dispatch_semaphore_t sema = dispatch_semaphore_create(0);
    __block BOOL authOk = NO;
    __block NSString *authErrMsg = nil;

    [ctx evaluatePolicy:LAPolicyDeviceOwnerAuthenticationWithBiometrics
        localizedReason:reason
                  reply:^(BOOL success, NSError * _Nullable error) {
        authOk = success;
        if (!success && error) {
            authErrMsg = error.localizedDescription;
        }
        dispatch_semaphore_signal(sema);
    }];

    dispatch_semaphore_wait(sema, DISPATCH_TIME_FOREVER);
    if (!authOk && err_buf != NULL && err_buf_len > 0) {
        const char *msg = authErrMsg ? authErrMsg.UTF8String : "Biometric authentication cancelled";
        strlcpy(err_buf, msg ? msg : "Biometric authentication cancelled", (size_t)err_buf_len);
    }
    return authOk ? 1 : 0;
}
