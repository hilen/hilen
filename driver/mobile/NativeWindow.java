package org.hilen.mobile;

import android.app.Dialog;
import android.graphics.Insets;
import android.graphics.Rect;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.FutureTask;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

final class NativeWindow extends Dialog implements TextWatcher, SurfaceHolder.Callback {
    private final Main owner;
    private long handle;
    private final EditText editor;
    private final FrameLayout content;
    private SurfaceView drawing;
    private volatile CountDownLatch ready = new CountDownLatch(1);
    private final float scale;
    private boolean typing;
    private boolean focused;
    private float downX, downY;

    private static native void event(long handle, int kind, long id, float x, float y, float pressure, byte[] text);
    private static native void metrics(long handle, int width, int height, float scale, int left, int top, int right, int bottom);

    private NativeWindow(Main activity, long pointer, String title) {
        super(activity, android.R.style.Theme_Material_NoActionBar);
        owner = activity;
        handle = pointer;
        scale = activity.getResources().getDisplayMetrics().density;
        setTitle(title);
        editor = new EditText(activity);
        editor.setBackground(null);
        editor.setTextColor(0);
        editor.setCursorVisible(false);
        editor.addTextChangedListener(this);
        content = new FrameLayout(activity);
        content.addView(editor);
        setContentView(content);
        setOnCancelListener(dialog -> send(3, null));
        getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            update();
            return view.onApplyWindowInsets(insets);
        });
        update();
    }

    private void update() {
        if (handle == 0) return;
        android.view.WindowMetrics info = getWindow().getWindowManager().getCurrentWindowMetrics();
        Rect size = info.getBounds();
        Insets i = info.getWindowInsets().getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
        metrics(handle, size.width(), size.height(), scale, i.left, i.top, i.right, i.bottom);
    }

    static NativeWindow open(long pointer, byte[] title, boolean visible) throws Exception {
        Main activity = Main.foreground.get();
        if (activity == null || !Main.firstFocus.await(5, java.util.concurrent.TimeUnit.SECONDS)) return null;
        FutureTask<NativeWindow> task = new FutureTask<>(() -> {
            NativeWindow window = new NativeWindow(activity, pointer, new String(title, StandardCharsets.UTF_8));
            if (visible) window.show();
            return window;
        });
        activity.runOnUiThread(task);
        return task.get();
    }

    @Override public void surfaceCreated(SurfaceHolder holder) {}
    @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        if (width > 0 && height > 0) ready.countDown();
    }
    @Override public void surfaceDestroyed(SurfaceHolder holder) {
        ready = new CountDownLatch(1);
    }

    Surface surface() throws Exception {
        FutureTask<SurfaceHolder> task = new FutureTask<>(() -> {
            if (!isShowing()) return null;
            if (drawing == null) {
                drawing = new SurfaceView(owner);
                drawing.getHolder().addCallback(this);
                content.addView(drawing, 0);
            }
            return drawing.getHolder();
        });
        owner.runOnUiThread(task);
        SurfaceHolder holder = task.get();
        if (holder == null || !ready.await(10, TimeUnit.SECONDS)) return null;
        Surface surface = holder.getSurface();
        return surface.isValid() ? surface : null;
    }

    boolean command(int op, int x, int y, int width, int height) throws Exception {
        FutureTask<Boolean> task = new FutureTask<>(() -> {
            if (op == 0) {
                handle = 0;
                dismiss();
            } else if (op == 1 || op == 2) {
                typing = op == 1;
                InputMethodManager keyboard = getContext().getSystemService(InputMethodManager.class);
                if (typing) {
                    editor.requestFocus();
                    keyboard.showSoftInput(editor, 0);
                } else {
                    keyboard.hideSoftInputFromWindow(editor.getWindowToken(), 0);
                    editor.setText("");
                }
            } else {
                editor.requestRectangleOnScreen(new Rect(Math.round(x*scale), Math.round(y*scale),
                    Math.round((x+width)*scale), Math.round((y+height)*scale)));
            }
            return true;
        });
        owner.runOnUiThread(task);
        return task.get();
    }

    private void send(int kind, String text) {
        if (handle != 0) event(handle, kind, 0, 0, 0, 0, text == null ? null : text.getBytes(StandardCharsets.UTF_8));
    }

    @Override public void onWindowFocusChanged(boolean active) {
        super.onWindowFocusChanged(active);
        if (focused == active) return;
        focused = active;
        send(active ? 14 : 13, null);
    }

    @Override public boolean dispatchKeyEvent(KeyEvent key) {
        if (key.getAction() == KeyEvent.ACTION_DOWN || key.getAction() == KeyEvent.ACTION_UP) {
            String name = KeyEvent.keyCodeToString(key.getKeyCode());
            if (name.startsWith("KEYCODE_")) name = name.substring(8);
            send(key.getAction() == KeyEvent.ACTION_DOWN ? 5 : 6, name);
        }
        return super.dispatchKeyEvent(key);
    }

    @Override public boolean dispatchTouchEvent(MotionEvent touch) {
        if (handle == 0) return false;
        int action = touch.getActionMasked();
        int index = touch.getActionIndex();
        for (int i = 0; i < touch.getPointerCount(); i++) {
            if (action != MotionEvent.ACTION_MOVE && action != MotionEvent.ACTION_CANCEL && i != index) continue;
            float x = touch.getX(i)/scale, y = touch.getY(i)/scale;
            int kind;
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                    downX = x;
                    downY = y;
                case MotionEvent.ACTION_POINTER_DOWN: kind = 9; break;
                case MotionEvent.ACTION_MOVE: kind = 10; break;
                case MotionEvent.ACTION_POINTER_UP:
                case MotionEvent.ACTION_UP: kind = 11; break;
                case MotionEvent.ACTION_CANCEL: kind = 12; break;
                default: continue;
            }
            event(handle, kind, touch.getPointerId(i), x, y, touch.getPressure(i), null);
            if (action == MotionEvent.ACTION_UP && Math.hypot(x-downX, y-downY) < 8)
                event(handle, 4, 0, x, y, 0, null);
        }
        return true;
    }

    @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
    @Override public void onTextChanged(CharSequence s, int start, int before, int count) {
        if (typing && count > 0) send(7, s.subSequence(start, start + count).toString());
    }
    @Override public void afterTextChanged(Editable s) {}
}
