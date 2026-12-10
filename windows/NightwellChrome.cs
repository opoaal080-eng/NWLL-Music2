using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shell;

namespace Nightwell.Native;

// Native resizing and keyboard semantics, with no Windows-drawn title bar.
internal static class NightwellChrome
{
    static readonly System.Runtime.CompilerServices.ConditionalWeakTable<Window,TerminalCodeLayer> TerminalLayers=new();
    internal static void RefreshTerminal(Window window){if(TerminalLayers.TryGetValue(window,out var layer))layer.Refresh();}
    internal static void Attach(Window window, bool main = false)
    {
        if (window.Content is not UIElement content) return;
        window.Content = null;
        window.WindowStyle = WindowStyle.None;
        window.SetResourceReference(Control.BackgroundProperty, "WindowBrush");
        WindowChrome.SetWindowChrome(window, new WindowChrome {
            CaptionHeight = 36, ResizeBorderThickness = new Thickness(6),
            GlassFrameThickness = new Thickness(0), CornerRadius = new CornerRadius(0),
            UseAeroCaptionButtons = false
        });
        var root = new Grid { ClipToBounds = true };
        root.SetResourceReference(Panel.BackgroundProperty, "WindowBrush");
        if(main && content is Grid shell)root.SetBinding(Panel.BackgroundProperty,new System.Windows.Data.Binding("Background"){Source=shell});
        if(main){void AdjustMaximized(){root.Margin=window.WindowState==WindowState.Maximized?new Thickness(7):new Thickness(0);}window.StateChanged+=(_,_)=>AdjustMaximized();AdjustMaximized();}
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(36) });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        var bar = new Grid { Background = Brushes.Transparent, Margin = new Thickness(12, 0, 10, 0) };
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        bar.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var title = new TextBlock { Text = main ? "Nightwell Music" : window.Title.Replace("Nightwell · ", ""),
            FontSize = 12, FontWeight = FontWeights.Medium, VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(6,0,8,0) };
        title.SetResourceReference(TextBlock.ForegroundProperty, "SecondaryBrush");
        bar.Children.Add(title);
        var actions = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(actions, 1); bar.Children.Add(actions);
        Button Action(string icon, string label, Action run) {
            var button = new Button { Style = (Style)Application.Current.FindResource("QuietButton"),
                Content = NightwellIcons.Draw(icon, 14), Width = 36, Height = 28, MinHeight = 0,
                Padding = new Thickness(0), Margin = new Thickness(2,0,0,0), ToolTip = label };
            AutomationProperties.SetName(button, label);
            WindowChrome.SetIsHitTestVisibleInChrome(button, true);
            button.Click += (_, _) => run();
            actions.Children.Add(button);
            return button;
        }
        if (main) {
            Action("minimize", "Свернуть", () => SystemCommands.MinimizeWindow(window));
            var maximize = Action("maximize", "Развернуть", () => {
                if (window.WindowState == WindowState.Maximized) SystemCommands.RestoreWindow(window);
                else SystemCommands.MaximizeWindow(window);
            });
            window.StateChanged += (_, _) => {
                bool full = window.WindowState == WindowState.Maximized;
                maximize.Content = NightwellIcons.Draw(full ? "restore" : "maximize", 14);
                maximize.ToolTip = full ? "Восстановить" : "Развернуть";
                AutomationProperties.SetName(maximize, maximize.ToolTip.ToString());
            };
        }
        else { window.ResizeMode = ResizeMode.CanResize; }
        Action("close", "Закрыть", () => window.Close());
        root.Children.Add(bar);
        Grid.SetRow(content, 1); root.Children.Add(content);
        var terminalLayer=new TerminalCodeLayer();Grid.SetRowSpan(terminalLayer,2);Panel.SetZIndex(terminalLayer,1000);root.Children.Add(terminalLayer);TerminalLayers.Add(window,terminalLayer);
        window.SetResourceReference(Control.FontFamilyProperty,"ThemeFont");
        window.Content = root;
        if (!main) window.PreviewKeyDown += (_, e) => { if (e.Key == Key.Escape) { e.Handled = true; window.Close(); } };
    }

    internal static bool Confirm(Window owner, string message, bool confirm = true)
    {
        var panel = new StackPanel { Margin = new Thickness(20) };
        panel.Children.Add(new TextBlock { Text = message, FontSize = 17, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0,0,0,20) });
        var window = new Window { Owner = owner, Title = "Nightwell Music", Width = 440,
            SizeToContent = SizeToContent.Height, ShowInTaskbar = false, WindowStartupLocation = WindowStartupLocation.CenterOwner,
            Content = panel, Style = (Style)Application.Current.FindResource(typeof(Window)) };
        var yes = new Button { Content = confirm ? "Подтвердить" : "Понятно", Style = (Style)Application.Current.FindResource("PrimaryButton"), IsDefault = true };
        yes.Click += (_, _) => window.DialogResult = true;
        panel.Children.Add(yes);
        if (confirm) panel.Children.Add(new Button { Content = "Отмена", IsCancel = true, Style = (Style)Application.Current.FindResource("QuietButton") });
        Attach(window);
        return window.ShowDialog() == true;
    }

    sealed record FileEntry(string Name, string FullPath, bool Directory) { public Geometry Icon => NightwellIcons.GeometryFor(Directory?"folder":"file"); }
    internal static string[] PickFiles(Window owner, bool multiple, params string[] extensions)
    {
        var panel = new Grid { Margin = new Thickness(20) };
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        panel.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        panel.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        var toolbar = new DockPanel { LastChildFill = true };
        var up = new Button { Content = NightwellIcons.Draw("back", 20), Style = (Style)Application.Current.FindResource("IconButton"), ToolTip = "На уровень выше", Margin = new Thickness(0,0,8,0) };
        DockPanel.SetDock(up, Dock.Left); toolbar.Children.Add(up);
        var go = new Button { Content = "Перейти", Style = (Style)Application.Current.FindResource("QuietButton") };
        DockPanel.SetDock(go, Dock.Right); toolbar.Children.Add(go);
        var address = new TextBox { MinWidth = 160 }; toolbar.Children.Add(address); panel.Children.Add(toolbar);
        var notice = new TextBlock { TextWrapping = TextWrapping.Wrap, Margin = new Thickness(4,8,4,8) };
        notice.SetResourceReference(TextBlock.ForegroundProperty, "SecondaryBrush"); Grid.SetRow(notice,1); panel.Children.Add(notice);
        var list = new ListBox { SelectionMode = multiple ? SelectionMode.Extended : SelectionMode.Single };
        var row=new FrameworkElementFactory(typeof(StackPanel));row.SetValue(StackPanel.OrientationProperty,Orientation.Horizontal);
        var glyph=new FrameworkElementFactory(typeof(System.Windows.Shapes.Path));glyph.SetBinding(System.Windows.Shapes.Path.DataProperty,new System.Windows.Data.Binding("Icon"));glyph.SetValue(FrameworkElement.WidthProperty,18d);glyph.SetValue(FrameworkElement.HeightProperty,18d);glyph.SetValue(FrameworkElement.MarginProperty,new Thickness(0,0,10,0));glyph.SetValue(System.Windows.Shapes.Path.StretchProperty,Stretch.Uniform);glyph.SetValue(System.Windows.Shapes.Path.StrokeProperty,Brushes.White);glyph.SetValue(System.Windows.Shapes.Path.StrokeThicknessProperty,1.5d);row.AppendChild(glyph);
        var name=new FrameworkElementFactory(typeof(TextBlock));name.SetBinding(TextBlock.TextProperty,new System.Windows.Data.Binding("Name"));name.SetValue(FrameworkElement.VerticalAlignmentProperty,VerticalAlignment.Center);row.AppendChild(name);list.ItemTemplate=new DataTemplate{VisualTree=row};
        Grid.SetRow(list,2); panel.Children.Add(list);
        var choose = new Button { Content = "Открыть", Style = (Style)Application.Current.FindResource("PrimaryButton"), IsEnabled = false, IsDefault = true };
        Grid.SetRow(choose,3); panel.Children.Add(choose);
        var window = new Window { Title = multiple ? "Добавить аудиофайлы" : "Выбрать файл", Owner = owner,
            Width = 650, Height = 540, MinWidth = 460, MinHeight = 340, ShowInTaskbar = false,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, Content = panel,
            Style = (Style)Application.Current.FindResource(typeof(Window)) };
        string current = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        string[] selected = Array.Empty<string>();
        void Load(string path) {
            try {
                path = Environment.ExpandEnvironmentVariables(path.Trim().Trim('"'));
                var directory = new DirectoryInfo(path);
                if (!directory.Exists) throw new IOException("Папка не найдена");
                var items = directory.EnumerateDirectories().OrderBy(x => x.Name, StringComparer.CurrentCultureIgnoreCase)
                    .Select(x => new FileEntry(x.Name, x.FullName, true)).Concat(
                    directory.EnumerateFiles().Where(x => extensions.Contains(x.Extension, StringComparer.OrdinalIgnoreCase))
                    .OrderBy(x => x.Name, StringComparer.CurrentCultureIgnoreCase).Select(x => new FileEntry(x.Name, x.FullName, false))).ToList();
                current = directory.FullName; address.Text = current; list.ItemsSource = items; notice.Text = "Выбери " + (multiple ? "один или несколько файлов" : "файл") + " · " + string.Join(", ",extensions);
            } catch (Exception ex) { notice.Text = ex.Message; }
        }
        void Accept() {
            if (list.SelectedItem is FileEntry folder && folder.Directory) { Load(folder.FullPath); return; }
            selected = list.SelectedItems.Cast<FileEntry>().Where(x => !x.Directory && File.Exists(x.FullPath)).Select(x => x.FullPath).ToArray();
            if (selected.Length > 0) window.DialogResult = true;
        }
        list.SelectionChanged += (_, _) => choose.IsEnabled = list.SelectedItems.Count > 0;
        list.MouseDoubleClick += (_, _) => Accept();
        choose.Click += (_, _) => Accept();
        up.Click += (_, _) => { var parent = Directory.GetParent(current); if (parent != null) Load(parent.FullName); else { list.ItemsSource = DriveInfo.GetDrives().Select(d => new FileEntry(d.Name,d.RootDirectory.FullName,true)).ToList(); } };
        go.Click += (_, _) => Load(address.Text);
        address.KeyDown += (_, e) => { if (e.Key == Key.Enter) { e.Handled = true; Load(address.Text); } };
        Load(current); Attach(window); return window.ShowDialog() == true ? selected : Array.Empty<string>();
    }
}
