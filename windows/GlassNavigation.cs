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
        glassScene.SetResourceReference(Panel.BackgroundProperty,"WindowBrush");
        foreach(var visual in visuals){workspace.Children.Remove(visual);Grid.SetRowSpan(visual,1);glassScene.Children.Add(visual);}
        Grid.SetRowSpan(glassScene,5);workspace.Children.Insert(0,glassScene);
        var mini=new Border{CornerRadius=new CornerRadius(14),IsHitTestVisible=false};
        mini.SetResourceReference(Border.BackgroundProperty,"DockBrush");
        mini.Margin=Dock.Margin;
        mini.Height=Dock.Height;
        mini.SetBinding(VisibilityProperty,new Binding("Visibility"){Source=Dock});
        Grid.SetRow(mini,3);
        workspace.Children.Insert(workspace.Children.IndexOf(Dock),mini);
        Dock.Background=Brushes.Transparent;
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
