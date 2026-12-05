package fun.nightwell.music;
import android.content.Context;
import android.view.View;
import android.widget.FrameLayout;

/** Weighted viewport with independent glass overlay and scroll-through content. */
final class DockContentHost extends FrameLayout{
    private final View content,glass;
    private final int glassHeight,extension;
    private boolean scrolling;
    private int systemBottom,imeExtra;
    DockContentHost(Context c,View content,View glass,int height,int extension){
        super(c);this.content=content;this.glass=glass;glassHeight=height;this.extension=extension;
        setClipChildren(false);setClipToPadding(false);glass.setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        addView(content,new FrameLayout.LayoutParams(-1,-1));addView(glass,new FrameLayout.LayoutParams(-1,height));
    }
    void scrolling(boolean enabled){if(scrolling!=enabled){scrolling=enabled;requestLayout();}}
    int overlap(){return scrolling?extension:0;}
    void insets(int system,int keyboard){if(systemBottom!=system||imeExtra!=keyboard){systemBottom=system;imeExtra=keyboard;requestLayout();}}
    @Override protected void onMeasure(int ws,int hs){
        int w=MeasureSpec.getSize(ws),h=MeasureSpec.getSize(hs);setMeasuredDimension(w,h);
        content.measure(MeasureSpec.makeMeasureSpec(w,MeasureSpec.EXACTLY),MeasureSpec.makeMeasureSpec(h+overlap(),MeasureSpec.EXACTLY));
        int horizontal=0;if(getParent() instanceof View){View p=(View)getParent();horizontal=p.getPaddingLeft()+p.getPaddingRight();}
        glass.measure(MeasureSpec.makeMeasureSpec(w+horizontal,MeasureSpec.EXACTLY),MeasureSpec.makeMeasureSpec(glassHeight+systemBottom,MeasureSpec.EXACTLY));
    }
    @Override protected void onLayout(boolean changed,int left,int top,int right,int bottom){
        int w=getWidth(),h=getHeight();content.layout(0,0,w,h+overlap());
        View parent=getParent() instanceof View?(View)getParent():null;
        int inset=parent==null?0:parent.getPaddingLeft();
        int end=parent==null?h+extension:parent.getHeight()-getTop()-imeExtra;
        glass.layout(-inset,end-glass.getMeasuredHeight(),-inset+glass.getMeasuredWidth(),end);
    }
}
