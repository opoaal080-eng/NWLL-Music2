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
    void OpenCompactNavigationMenu()
    {
        var menu=new ContextMenu{PlacementTarget=NavigationMenu,Placement=System.Windows.Controls.Primitives.PlacementMode.Bottom};
        void Add(string title,string icon,Action action){var item=new MenuItem{Header=title,Icon=NightwellIcons.Draw(icon,18)};item.Click+=(_,_)=>action();menu.Items.Add(item);}
        Add("Настройки","settings",OpenSettingsPane);
        Add("Профиль","user",OpenProfilePane);
        Add("Слушать вместе","together",TogetherWindow);
        Add("Продолжить здесь","continue",()=>_=Guard(ContinueHere));
        Add("Настроить подборку","sliders",()=>_=Guard(TasteSettings));
        Add("Nightwell Premium","premium",OpenPremiumPane);
        menu.IsOpen=true;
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
        ApplyQueueSpace();
        NavigationMenu.ToolTip=width<1040?"Меню":expanded?"Скрыть боковую панель":"Показать боковую панель";
    }
}
