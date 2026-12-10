using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;

namespace Nightwell.Native;
public partial class MainWindow
{
    void AddDesktopMenuAction(ContextMenu menu,string icon,string label,Action action)
    {
        var item=new MenuItem{Header=label,Icon=NightwellIcons.Draw(icon,18)};
        item.Click+=(_,_)=>action();menu.Items.Add(item);
    }
    void OpenDesktopMenu(ContextMenu menu,UIElement owner)
    {
        menu.PlacementTarget=owner;
        menu.Placement=PlacementMode.Bottom;
        menu.MinWidth=260;menu.MaxWidth=360;
        menu.HorizontalOffset=owner is FrameworkElement element?element.ActualWidth-260:0;
        menu.VerticalOffset=6;menu.IsOpen=true;
    }
    void HomeMoreClick(object sender,RoutedEventArgs e)
    {
        var menu=new ContextMenu();
        AddDesktopMenuAction(menu,"sliders","Настроить подборку",()=>_=Guard(TasteSettings));
        AddDesktopMenuAction(menu,"repeat","Новая подборка",()=>_=NewWave());
        AddDesktopMenuAction(menu,"together","Слушать вместе",TogetherWindow);
        OpenDesktopMenu(menu,(UIElement)sender);
    }
    void HomeDailyClick(object sender,RoutedEventArgs e)=>_=Guard(()=>BrowsePlaylists(true));
    void HomeContinueClick(object sender,RoutedEventArgs e)=>_=Guard(ContinueHere);
}
