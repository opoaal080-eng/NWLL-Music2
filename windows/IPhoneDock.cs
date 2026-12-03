using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;

namespace Nightwell.Native;

public partial class MainWindow
{
    readonly Dictionary<string, Button> iphoneTabs = new();
    bool homeHoldConsumed;
    Grid? compactNavigation;
    void ProfileHeaderClick(object sender,RoutedEventArgs e)=>OpenProfilePane();
    void SetupIPhoneGestures()
    {
        var hold=new System.Windows.Threading.DispatcherTimer {Interval=TimeSpan.FromMilliseconds(600)};
        hold.Tick+=async (_,_)=>{hold.Stop();if(!HomePlay.IsPressed)return;homeHoldConsumed=true;await NewWave();};
        HomePlay.PreviewMouseLeftButtonDown+=(_,_)=>{homeHoldConsumed=false;hold.Start();};
        HomePlay.PreviewMouseLeftButtonUp+=(_,_)=>hold.Stop();
        HomePlay.LostMouseCapture+=(_,_)=>hold.Stop();
        HomePlay.MouseLeave+=(_,_)=>hold.Stop();
        HomePlay.PreviewKeyDown+=(_,_)=>homeHoldConsumed=false;
        HomePlay.ToolTip="Нажми для воспроизведения, удерживай для новой подборки";
        var menu=new ContextMenu();
        var next=new MenuItem{Header="Новая подборка"};next.Click+=async(_,_)=>await NewWave();menu.Items.Add(next);
        var settings=new MenuItem{Header="Настроить подборку"};settings.Click+=async(_,_)=>await Guard(TasteSettings);menu.Items.Add(settings);
        HomePlay.ContextMenu=menu;
        SetupSmartRepeat();
    }
    void SetupIPhoneDock(Grid workspace)
    {
        workspace.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        foreach (UIElement element in workspace.Children)
            if (Grid.GetRowSpan(element) == 4) Grid.SetRowSpan(element, 5);
        SetupGlassScene(workspace);
        var bar = new Grid { Height = 40, Width = 168, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment=VerticalAlignment.Center, Margin = new Thickness(0) };
        compactNavigation=bar;

        var names = new[] { "Главная", "Поиск", "Медиатека" };
        foreach (var name in names) bar.ColumnDefinitions.Add(new ColumnDefinition());
        void Add(string name, string icon, int column, Action action)
        {
            var button = new Button { Style = (Style)FindResource("QuietButton"), MinHeight = 36, Height=36,
                Padding = new Thickness(0), Margin = new Thickness(4,0,4,0),
                Content = NightwellIcons.Draw(icon, 22), ToolTip = name };
            AutomationProperties.SetName(button, name);
            button.Click += (_, _) => action();
            Grid.SetColumn(button,column); bar.Children.Add(button); iphoneTabs[name] = button;
        }
        Add("Главная","home",0,() => Show("Главная"));
        Add("Поиск","search",1,() => Show("Поиск"));
        Add("Медиатека","library",2,() => Show("Медиатека"));
        Grid.SetColumn(bar,1); Header.Children.Add(bar);
        UpdateIPhoneTabs();
    }
    void UpdateIPhoneTabs()
    {
        foreach (var tab in iphoneTabs)
        {
            bool active = tab.Key == "Медиатека" ? screen != "Главная" && screen != "Поиск" : screen == tab.Key;
            tab.Value.Opacity = active ? 1 : .46;
        }
    }
}
