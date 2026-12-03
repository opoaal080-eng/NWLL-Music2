using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;

namespace Nightwell.Native;
public partial class MainWindow
{
    bool sidebarWanted=true;
    void SetupDesktopSizing()
    {
        SizeChanged+=(_,_)=>ApplyDesktopSizing();
        Loaded+=(_,_)=>ApplyDesktopSizing();
        PlayerPage.IsVisibleChanged+=(_,_)=>ApplyDesktopSizing();
        LyricsPanel.IsVisibleChanged+=(_,_)=>PlayerArtworkBox.Visibility=LyricsPanel.IsVisible?Visibility.Collapsed:Visibility.Visible;
        ApplyDesktopSizing();
    }
    void ApplyDesktopSizing()
    {
        if(desktopSidebar==null||sidebarColumn==null)return;
        double width=ActualWidth>0?ActualWidth:Width;
        bool expanded=sidebarWanted&&width>=1040&&!backgroundOnly&&PlayerPage.Visibility!=Visibility.Visible;
        desktopSidebar.Visibility=expanded?Visibility.Visible:Visibility.Collapsed;
        sidebarColumn.Width=new GridLength(expanded?208:0);
        if(compactNavigation!=null)compactNavigation.Visibility=expanded||PlayerPage.Visibility==Visibility.Visible?Visibility.Collapsed:Visibility.Visible;
        NavigationMenu.Visibility=width>=1040&&PlayerPage.Visibility!=Visibility.Visible?Visibility.Visible:Visibility.Collapsed;
        NavigationMenu.ToolTip=expanded?"Скрыть боковую панель":"Показать боковую панель";
    }
}
