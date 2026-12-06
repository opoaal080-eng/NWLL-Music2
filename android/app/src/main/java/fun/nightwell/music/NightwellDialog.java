package fun.nightwell.music;

import android.app.Dialog;
import android.content.Context;
import android.content.DialogInterface;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import java.util.LinkedHashMap;

/** App-owned sheet chrome, titles, options and action buttons. No platform AlertDialog layout. */
final class NightwellDialog extends Dialog {
    private final Builder spec;
    private final LinkedHashMap<Integer,Button> buttons=new LinkedHashMap<>();
    private boolean navigation;
    private boolean tall;
    private boolean artistStyle;
    private boolean quietPanel;
    NightwellDialog panelSurface(){quietPanel=true;navigation=true;tall=true;return this;}
    private LinearLayout artistHeader;
    NightwellDialog artistSurface(){artistStyle=true;return this;}
    void artistPhoto(android.graphics.Bitmap bitmap){
        if(!artistStyle||artistHeader==null||bitmap==null)return;
        android.graphics.Bitmap tiny=android.graphics.Bitmap.createScaledBitmap(bitmap,12,12,true);
        android.graphics.drawable.BitmapDrawable image=new android.graphics.drawable.BitmapDrawable(getContext().getResources(),tiny);
        image.setGravity(Gravity.FILL);
        GradientDrawable fade=new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,new int[]{0x66000000,0x33000000});
        artistHeader.setBackground(new android.graphics.drawable.LayerDrawable(new android.graphics.drawable.Drawable[]{image,fade}));
    }
    private Runnable backAction,extraAction;
    private LinearLayout shell;
    private final float density;
    private NightwellDialog(Builder builder){super(builder.context,android.R.style.Theme_Material_Dialog_NoActionBar);spec=builder;density=getContext().getResources().getDisplayMetrics().density;setCancelable(true);setCanceledOnTouchOutside(true);}
    void presentation(boolean navigation){this.navigation=navigation;}
    NightwellDialog tall(){this.navigation=true;this.tall=true;return this;}
    NightwellDialog back(Runnable action){backAction=action;return this;}
    NightwellDialog extra(Runnable action){extraAction=action;return this;}
    Button getButton(int which){return buttons.get(which);}
    private int dp(float n){return Math.round(n*density);}
    private GradientDrawable shape(int color,int radius){return NightwellMaterial.shape(getContext(),new int[]{color,color},radius);}
    private StateListDrawable touch(int color,int radius){if(Color.alpha(color)==255){StateListDrawable state=new StateListDrawable();state.addState(new int[]{android.R.attr.state_pressed},shape(color,radius));state.addState(new int[]{},shape(color,radius));return state;}return NightwellMaterial.touch(getContext(),color,radius);}
    private TextView text(CharSequence text,int size){TextView v=new TextView(getContext());v.setText(text);v.setTextSize(size);v.setTextColor(0xfff4f4f5);v.setIncludeFontPadding(false);v.setGravity(Gravity.CENTER_VERTICAL);return v;}
    private LinearLayout column(){LinearLayout v=new LinearLayout(getContext());v.setOrientation(LinearLayout.VERTICAL);return v;}
    @Override protected void onCreate(Bundle state){
        super.onCreate(state);requestWindowFeature(Window.FEATURE_NO_TITLE);
        shell=new BoundedColumn(getContext());shell.setOrientation(LinearLayout.VERTICAL);shell.setPadding(dp(20),dp(12),dp(20),dp(16));shell.setClipToPadding(false);
        if(artistStyle){
            int[] colors;
            switch(NightwellMaterial.theme(getContext())){case "vice":colors=new int[]{0xff241238,0xff10091c,0xff000000};break;case "winter":colors=new int[]{0xff10241d,0xff091511,0xff000000};break;default:colors=new int[]{0xff090b10,0xff000000,0xff000000};}
            shell.setBackground(NightwellMaterial.shape(getContext(),colors,30));
        }else shell.setBackground(NightwellMaterial.sheet(getContext(),quietPanel?32:40));
        View handle=new View(getContext());handle.setBackground(shape(0xff56575c,3));LinearLayout.LayoutParams hp=new LinearLayout.LayoutParams(dp(36),dp(4));hp.gravity=Gravity.CENTER_HORIZONTAL;hp.bottomMargin=dp(8);if(!quietPanel)shell.addView(handle,hp);
        if(spec.title!=null&&spec.title.length()>0){
            LinearLayout header=new LinearLayout(getContext());header.setGravity(Gravity.CENTER_VERTICAL);if(artistStyle)artistHeader=header;
            if(backAction!=null){NativeIconButton back=new NativeIconButton(getContext());back.setText("‹");back.setTextSize(21);back.setGravity(Gravity.CENTER);back.setTextColor(Color.WHITE);back.setBackground(quietPanel?null:touch(0x18ffffff,22));back.setContentDescription("Назад");back.setOnClickListener(v->{dismiss();backAction.run();});header.addView(back,new LinearLayout.LayoutParams(dp(44),dp(44)));}else if(!tall)header.addView(new View(getContext()),new LinearLayout.LayoutParams(dp(extraAction!=null?84:44),dp(44)));
            TextView title=text(spec.title,quietPanel?21:tall?(backAction==null?28:23):20);title.setGravity(tall?Gravity.CENTER_VERTICAL:Gravity.CENTER);title.setTypeface(Typeface.DEFAULT,Typeface.BOLD);title.setMaxLines(tall?1:2);title.setEllipsize(android.text.TextUtils.TruncateAt.END);if(tall)title.setAutoSizeTextTypeUniformWithConfiguration(17,quietPanel?21:backAction==null?28:23,1,android.util.TypedValue.COMPLEX_UNIT_SP);title.setPadding(dp(quietPanel?0:tall&&backAction!=null?11:4),0,dp(4),0);header.addView(title,new LinearLayout.LayoutParams(0,-2,1));
            if(extraAction!=null){NativeIconButton more=new NativeIconButton(getContext());more.setText("⋯");more.setGravity(Gravity.CENTER);more.setTextColor(Color.WHITE);more.setBackground(quietPanel?null:touch(0x18ffffff,22));more.setContentDescription("Дополнительные настройки");more.setOnClickListener(v->extraAction.run());header.addView(more,new LinearLayout.LayoutParams(dp(40),dp(40)));}
            NativeIconButton close=new NativeIconButton(getContext());close.setText("×");close.setTextSize(20);close.setTextColor(0xffe6e6e8);close.setGravity(Gravity.CENTER);close.setBackground(quietPanel?null:touch(0x14ffffff,20));close.setContentDescription("Закрыть");close.setOnClickListener(v->dismiss());header.addView(close,new LinearLayout.LayoutParams(dp(44),dp(44)));
            LinearLayout.LayoutParams p=new LinearLayout.LayoutParams(-1,-2);p.bottomMargin=dp(12);shell.addView(header,p);
        }
        LinearLayout content=column();
        // The sheet already owns horizontal insets. Avoid double padding on unstyled custom form roots.
        normalizeContentInsets(spec.view);
        if(spec.message!=null&&spec.message.length()>0){TextView message=text(spec.message,15);message.setTextColor(NightwellMaterial.secondary(getContext()));message.setLineSpacing(dp(3),1f);message.setPadding(dp(2),dp(3),dp(2),dp(13));content.addView(message,new LinearLayout.LayoutParams(-1,-2));}
        if(spec.items!=null){for(int i=0;i<spec.items.length;i++){final int index=i;TextView item=text(spec.items[i],16);item.setPadding(dp(14),dp(12),dp(14),dp(12));item.setMinHeight(dp(48));item.setBackground(touch(0x12ffffff,15));item.setOnClickListener(v->{dismiss();if(spec.itemListener!=null)spec.itemListener.onClick(this,index);});LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.bottomMargin=dp(6);content.addView(item,lp);}}
        if(spec.view instanceof ScrollView&&content.getChildCount()==0){shell.addView(spec.view,new LinearLayout.LayoutParams(-1,tall?0:-2,1));}
        else {
            if(spec.view!=null)content.addView(spec.view,new LinearLayout.LayoutParams(-1,-2));
            ScrollView scroll=new ScrollView(getContext());scroll.setFillViewport(false);scroll.setVerticalScrollBarEnabled(false);scroll.setClipToPadding(false);scroll.addView(content,new ScrollView.LayoutParams(-1,-2));shell.addView(scroll,new LinearLayout.LayoutParams(-1,tall?0:-2,1));
        }
        if(!spec.actions.isEmpty()){
            LinearLayout actions=column();actions.setPadding(0,dp(10),0,0);
            for(int which:new int[]{BUTTON_POSITIVE,BUTTON_NEUTRAL,BUTTON_NEGATIVE}){
                Action action=spec.actions.get(which);if(action==null)continue;Button button=new Button(getContext());button.setAllCaps(false);button.setText(action.label);button.setTextSize(15);button.setTypeface(Typeface.DEFAULT,Typeface.BOLD);button.setIncludeFontPadding(false);button.setGravity(Gravity.CENTER);button.setPadding(dp(12),dp(8),dp(12),dp(8));button.setMinHeight(dp(46));button.setMinimumHeight(dp(46));button.setElevation(0);button.setStateListAnimator(null);
                int accent=NightwellThemeView.accent(getContext().getSharedPreferences("appearance",Context.MODE_PRIVATE).getString("nw-appearance-theme","standard"));
                button.setTextColor(which==BUTTON_POSITIVE?Color.BLACK:0xffe5e5ea);button.setBackground(touch(which==BUTTON_POSITIVE?accent:0x18ffffff,23));
                button.setOnClickListener(v->{dismiss();if(action.listener!=null)action.listener.onClick(this,which);});buttons.put(which,button);LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);if(actions.getChildCount()>0)lp.topMargin=dp(8);actions.addView(button,lp);
            }shell.addView(actions,new LinearLayout.LayoutParams(-1,-2));
        }
        setContentView(shell);
        Window window=getWindow();if(window!=null){window.setBackgroundDrawableResource(android.R.color.transparent);window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);window.setDimAmount(.40f);window.setGravity(quietPanel?Gravity.CENTER:Gravity.BOTTOM|Gravity.CENTER_HORIZONTAL);window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);window.setNavigationBarColor(0xff111216);if(!artistStyle)NightwellGlass.install(window,shell,quietPanel?32:40);}
    }
    private void normalizeContentInsets(View view){
        if(view instanceof ScrollView){ScrollView scroll=(ScrollView)view;scroll.setClipToPadding(false);scroll.setVerticalScrollBarEnabled(false);if(scroll.getChildCount()==1)normalizeContentInsets(scroll.getChildAt(0));return;}
        if(view instanceof LinearLayout&&view.getBackground()==null){view.setPadding(0,Math.min(view.getPaddingTop(),dp(8)),0,Math.min(view.getPaddingBottom(),dp(8)));}
    }
    @Override protected void onStart(){super.onStart();Window w=getWindow();if(w==null)return;int screen=getContext().getResources().getDisplayMetrics().widthPixels;boolean landscape=getContext().getResources().getConfiguration().orientation==2;int width=Math.max(dp(240),Math.min(dp(landscape?600:520),screen-dp(quietPanel?40:16)));int height=quietPanel?Math.min(dp(618),(int)(getContext().getResources().getDisplayMetrics().heightPixels*(landscape?.88f:.84f))):tall?(int)(getContext().getResources().getDisplayMetrics().heightPixels*(landscape?.88f:.82f)):-2;w.setLayout(width,height);WindowManager.LayoutParams lp=w.getAttributes();lp.y=quietPanel?0:dp(8);lp.windowAnimations=0;w.setAttributes(lp);
        if(android.animation.ValueAnimator.areAnimatorsEnabled()){shell.setAlpha(1f);shell.setTranslationY(dp(26));shell.animate().translationY(0).setDuration(260).setInterpolator(new android.view.animation.DecelerateInterpolator()).start();}
    }
    private final class BoundedColumn extends LinearLayout{
        BoundedColumn(Context context){super(context);}
        @Override protected void onMeasure(int width,int height){int screen=getContext().getResources().getDisplayMetrics().heightPixels;int max=(int)(screen*(navigation?.89f:.85f));int given=MeasureSpec.getSize(height);if(MeasureSpec.getMode(height)!=MeasureSpec.UNSPECIFIED&&given>0)max=Math.min(max,given);super.onMeasure(width,MeasureSpec.makeMeasureSpec(max,tall&&MeasureSpec.getMode(height)==MeasureSpec.EXACTLY?MeasureSpec.EXACTLY:MeasureSpec.AT_MOST));}
    }
    private static final class Action{final CharSequence label;final DialogInterface.OnClickListener listener;Action(CharSequence label,DialogInterface.OnClickListener listener){this.label=label;this.listener=listener;}}
    static final class Builder{
        final Context context;CharSequence title,message;View view;CharSequence[] items;DialogInterface.OnClickListener itemListener;final LinkedHashMap<Integer,Action> actions=new LinkedHashMap<>();
        Builder(Context context){this.context=context;}
        Builder setTitle(CharSequence value){title=value;return this;}
        Builder setMessage(CharSequence value){message=value;return this;}
        Builder setView(View value){view=value;return this;}
        Builder setItems(CharSequence[] value,DialogInterface.OnClickListener listener){items=value;itemListener=listener;return this;}
        Builder setPositiveButton(CharSequence label,DialogInterface.OnClickListener action){actions.put(BUTTON_POSITIVE,new Action(label,action));return this;}
        Builder setNeutralButton(CharSequence label,DialogInterface.OnClickListener action){actions.put(BUTTON_NEUTRAL,new Action(label,action));return this;}
        Builder setNegativeButton(CharSequence label,DialogInterface.OnClickListener action){actions.put(BUTTON_NEGATIVE,new Action(label,action));return this;}
        NightwellDialog create(){return new NightwellDialog(this);}
        NightwellDialog show(){NightwellDialog dialog=create();dialog.show();return dialog;}
    }
}
