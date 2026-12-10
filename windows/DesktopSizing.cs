using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;

namespace Nightwell.Native;
public partial class MainWindow
{
    bool sidebarWanted=false;
    void SetupDesktopSizing()
    {
        SizeChanged+=(_,_)=>ApplyDesktopSizing();
        if(desktopWorkspace!=null)desktopWorkspace.SizeChanged+=(_,_)=>ApplyWorkspaceGeometry();
        Loaded+=(_,_)=>ApplyDesktopSizing();
        PlayerPage.IsVisibleChanged+=(_,_)=>ApplyDesktopSizing();
        LyricsPanel.IsVisibleChanged+=(_,_)=>PlayerArtworkBox.Visibility=LyricsPanel.Visibility==Visibility.Visible?Visibility.Collapsed:Visibility.Visible;
        ApplyDesktopSizing();
    }
    void OpenCompactNavigationMenu()
    {
        var menu=new ContextMenu{PlacementTarget=NavigationMenu,Placement=System.Windows.Controls.Primitives.PlacementMode.Bottom};
        void Add(string title,string icon,Action action){var item=new MenuItem{Header=title,Icon=NightwellIcons.Draw(icon,18)};item.Click+=(_,_)=>action();menu.Items.Add(item);}
        Add("Настройки","settings",OpenSettingsPane);
        Add("Профиль","user",OpenProfilePane);

        OpenDesktopMenu(menu,NavigationMenu);
    }
    void ApplyWorkspaceGeometry(){
        double w=desktopWorkspace?.ActualWidth??Width; if(w<=0)w=Width;
        bool narrow=w<930;
        MiniRightControls.Width=narrow?182:218;
        MiniVolumeValue.Visibility=narrow?Visibility.Collapsed:Visibility.Visible;
        MiniVolumeLabelColumn.Width=new GridLength(narrow?0:38);
        PlayerLayout.Margin=new Thickness(w<900?20:36,8,w<900?20:36,20);
        PlayerLayout.ColumnDefinitions[1].Width=new GridLength(w<900?24:48);
        double coverSize=w<900?228:w<1200?270:320;
        LyricsSmallCover.Width=LyricsSmallCover.Height=coverSize;
        LyricsSmallCover.Clip=new RectangleGeometry(new Rect(0,0,coverSize,coverSize),18,18);
        ApplyQueueSpace();
    }
    void ApplyDesktopSizing()
    {
        if(desktopSidebar==null||sidebarColumn==null)return;
        double width=ActualWidth>0?ActualWidth:Width;
        bool expanded=sidebarWanted&&width>=1040&&!backgroundOnly&&PlayerPage.Visibility!=Visibility.Visible;
        desktopSidebar.Visibility=expanded?Visibility.Visible:Visibility.Collapsed;
        sidebarColumn.Width=new GridLength(expanded?224:0);
        if(compactNavigation!=null)compactNavigation.Visibility=expanded||PlayerPage.Visibility==Visibility.Visible?Visibility.Collapsed:Visibility.Visible;
        bool full=PlayerPage.Visibility==Visibility.Visible;
        if(!backgroundOnly){Header.Visibility=full?Visibility.Collapsed:Visibility.Visible;HeaderRow.Height=new GridLength(full?0:56);}
        LogoHome.Visibility=expanded?Visibility.Collapsed:Visibility.Visible;
        NavigationMenu.Visibility=PlayerPage.Visibility!=Visibility.Visible?Visibility.Visible:Visibility.Collapsed;
        NavigationMenu.Content=NightwellIcons.Draw(width<1040?"more":"sidebar",21);
        ApplyWorkspaceGeometry();
        RefreshRemoteHandoff();
        NavigationMenu.ToolTip=width<1040?"Меню":expanded?"Скрыть боковую панель":"Показать боковую панель";
    }
}
