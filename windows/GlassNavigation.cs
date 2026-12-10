using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Shapes;

namespace Nightwell.Native;
public partial class MainWindow
{
    Grid? glassScene;
    string lastAnimatedScreen="";
    void SetupGlassScene(Grid workspace)
    {
        // Keep only the ambient visuals in the sampled layer. Never sample the controls
        // or the glass itself: that would create a recursive VisualBrush.
        var visuals=new UIElement[]{ViceSunsetBackdrop,VicePalmFoliage,ViceScrim,PlayerAmbientLayer,Ribbon,SnowScene};
        glassScene=new Grid{IsHitTestVisible=false,ClipToBounds=true};
        glassScene.Background=Brushes.Transparent;
        foreach(var visual in visuals){workspace.Children.Remove(visual);Grid.SetRowSpan(visual,1);glassScene.Children.Add(visual);}
        Grid.SetRowSpan(glassScene,5);workspace.Children.Insert(0,glassScene);
        var mini=new Border{IsHitTestVisible=false,Background=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(0,1),GradientStops=new GradientStopCollection{new GradientStop(Colors.Transparent,0),new GradientStop(Color.FromArgb(15,8,10,15),.45),new GradientStop(Color.FromArgb(45,8,10,15),1)}}};
        mini.Margin=new Thickness(0,-24,0,0);
        mini.SetBinding(VisibilityProperty,new Binding("Visibility"){Source=Dock});
        Grid.SetRow(mini,3);
        workspace.Children.Insert(workspace.Children.IndexOf(Dock),mini);
        Dock.Background=Brushes.Transparent;
        // Fade only the scroll viewport at its clipped edge. Never blur the actual controls.
        AddScrollEdgeFade(DesktopHomeScroll,26);
        AddScrollEdgeFade(Tracks,24);
    }
    void AddScrollEdgeFade(FrameworkElement element,double pixels){
        var mask=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(0,1),GradientStops=new GradientStopCollection{new GradientStop(Colors.White,0),new GradientStop(Colors.White,.9),new GradientStop(Colors.Transparent,1)}};
        void Update(){double h=element.ActualHeight;mask.GradientStops[1].Offset=h>pixels?1-pixels/h:0;}
        element.OpacityMask=mask;element.SizeChanged+=(_,_)=>Update();Update();
    }
    Grid MakeGlass(double radius)
    {
        var glass=new Grid{IsHitTestVisible=false,ClipToBounds=true};
        var snapshot=new VisualBrush(glassScene){ViewboxUnits=BrushMappingMode.Absolute,Stretch=Stretch.Fill,AutoLayoutContent=false};
        var sample=new Rectangle{Fill=snapshot,Effect=new BlurEffect{Radius=17,RenderingBias=RenderingBias.Performance}};
        glass.Children.Add(sample);
        var tint=new Border{CornerRadius=new CornerRadius(radius)};
        tint.SetResourceReference(Border.BackgroundProperty,"DockBrush");glass.Children.Add(tint);
        Rect previous=Rect.Empty;
        glass.LayoutUpdated+=(_,_)=>{
            if(glassScene==null||!glass.IsVisible||glass.ActualWidth<1||glass.ActualHeight<1)return;
            try{
                var origin=glass.TranslatePoint(new Point(0,0),glassScene);
                var rect=new Rect(origin,new Size(glass.ActualWidth,glass.ActualHeight));
                if(rect==previous)return;
                previous=rect;snapshot.Viewbox=rect;
                glass.Clip=new RectangleGeometry(new Rect(0,0,rect.Width,rect.Height),radius,radius);
            }catch(InvalidOperationException){}
        };
        return glass;
    }
    void SetupPageTransitions()
    {
        foreach(var page in new FrameworkElement[]{Home,Library,PlayerPage})
            page.IsVisibleChanged+=(_,_)=>{if(page.IsVisible)AnimatePage(page);};
    }
    void AnimatePage(FrameworkElement page)
    {
        if(IsDesignPreview||!IsLoaded||!SystemParameters.ClientAreaAnimation)return;
        var easing=new CubicEase{EasingMode=EasingMode.EaseOut};
        page.BeginAnimation(OpacityProperty,new DoubleAnimation(.25,1,TimeSpan.FromMilliseconds(180)){EasingFunction=easing,FillBehavior=FillBehavior.Stop});
    }
    void AnimateNavigation(string destination)
    {
        if(destination==lastAnimatedScreen)return;
        lastAnimatedScreen=destination;
        AnimatePage(destination=="Главная"?Home:Library);
    }
}
