#include "../../std/hotkeys.c"
#include <assert.h>

int main(void) {
    HkKey key={.active=true,.id={42,7}};
    HkKey second={.active=true,.id={42,8},.next=&key};
    hk_keys=&second;
    EventRef event;
    assert(CreateEvent(NULL,kEventClassKeyboard,kEventHotKeyPressed,0,0,&event)==noErr);
    assert(SetEventParameter(event,kEventParamDirectObject,typeEventHotKeyID,sizeof(key.id),&key.id)==noErr);
    assert(hk_event(NULL,event,NULL)==noErr);
    assert(!second.pending);
    assert(hk_poll(&key)==1 && key.pending==0);
    ReleaseEvent(event);
    assert(hk_close(&key) && !second.next);
    assert(hk_close(&second) && !hk_keys);
}
