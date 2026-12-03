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
    void SetupIPhoneDock(Grid workspace)
    {
        workspace.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        foreach (UIElement element in workspace.Children)
            if (Grid.GetRowSpan(element) == 4) Grid.SetRowSpan(element, 5);
        var bar = new Grid { Height = 50, MaxWidth = 460, HorizontalAlignment = HorizontalAlignment.Stretch,
            Margin = new Thickness(20,0,20,10) };
        var names = new[] { "Главная", "Поиск", "Медиатека" };
        foreach (var name in names) bar.ColumnDefinitions.Add(new ColumnDefinition());
        void Add(string name, string icon, int column, Action action)
        {
            var button = new Button { Style = (Style)FindResource("QuietButton"), MinHeight = 44,
                Padding = new Thickness(0), Margin = new Thickness(4,0,4,0),
                Content = NightwellIcons.Draw(icon, 25), ToolTip = name };
            AutomationProperties.SetName(button, name);
            button.Click += (_, _) => action();
            Grid.SetColumn(button,column); bar.Children.Add(button); iphoneTabs[name] = button;
        }
        Add("Главная","home",0,() => Show("Главная"));
        Add("Поиск","search",1,() => Show("Поиск"));
        Add("Медиатека","library",2,() => Show("Плейлисты"));
        bar.SetBinding(VisibilityProperty,new Binding("Visibility") { Source = Dock });
        Grid.SetRow(bar,4); workspace.Children.Add(bar);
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
