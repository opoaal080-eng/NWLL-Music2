using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Data;

namespace Nightwell.Native;

// Desktop navigation follows the native iPhone hierarchy but uses a persistent
// library rail, an in-window queue and full-workspace account/settings panels.
public partial class MainWindow
{
    Grid? desktopShell;
    Grid? desktopWorkspace;
    Border? desktopSidebar;
    ColumnDefinition? sidebarColumn;
    readonly Dictionary<string, Button> sectionButtons = new();
    Border? queuePane, settingsPane, profilePane;
    ListBox? queueList, playlistDirectory;
    TextBlock? accountSummary, queueSummary;
    Button? signInButton, signOutButton, libraryBackButton;
    Slider? transitionControl, normalizationControl;
    TextBlock? transitionText, normalizationText;
    CheckBox? autoDownloadsControl, syncedLyricsControl;
    bool settingsReady;
    bool sidebarBeforeBackground = false;

    Brush RailBackground => (Brush)FindResource("RailBrush");
    Brush PaneBackground => (Brush)FindResource("PaneBrush");
    Brush SelectedBackground => (Brush)FindResource("SidebarSelectionBrush");
    Brush SecondaryText => (Brush)FindResource("SideSecondaryBrush");

    void SetupDesktopLayout()
    {
        var existing = Content as Grid;
        if (existing == null) return;
        Content = null;

        MinWidth = 800;
        MinHeight = 620;
        Width = 1280;
        Height = 820;

        desktopShell = new Grid { Background = DesktopGradient() };
        sidebarColumn = new ColumnDefinition { Width = new GridLength(0) };
        desktopShell.ColumnDefinitions.Add(sidebarColumn);
        desktopShell.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        desktopSidebar = CreateSidebar();
        Grid.SetColumn(desktopSidebar, 0);
        desktopShell.Children.Add(desktopSidebar);
        // The ambient scene owns the whole workspace, including header and mini-player.
        existing.Margin = new Thickness(0);
        desktopWorkspace = existing;
        SetupIPhoneDock(existing);
        if(glassScene!=null){existing.Children.Remove(glassScene);Grid.SetRowSpan(glassScene,1);Grid.SetColumnSpan(glassScene,2);desktopShell.Children.Insert(0,glassScene);var dither=GradientDither();Grid.SetColumnSpan(dither,2);desktopShell.Children.Insert(1,dither);}
        Grid.SetColumn(existing, 1);
        desktopShell.Children.Add(existing);
        Content = desktopShell;
        SetupDesktopSizing();

        // The home page has only the primary listening actions.
        HomeHeading.HorizontalAlignment = HorizontalAlignment.Left;
        HomeHeading.Margin = new Thickness(0);
        DesktopHomeShortcuts.SizeChanged+=(_,_)=>DesktopHomeShortcuts.Columns=DesktopHomeShortcuts.ActualWidth>=900?4:DesktopHomeShortcuts.ActualWidth>=620?3:2;
        DesktopRecentTracks.SizeChanged+=(_,_)=>ResizeDesktopRecentCards();
        if (HomeHeading.Children.Count >= 3)
        {
            if (HomeHeading.Children[0] is TextBlock eyebrow)
            {
                eyebrow.Text = "ТВОЯ МУЗЫКА";
                eyebrow.TextAlignment = TextAlignment.Left;
            }
            if (HomeHeading.Children[1] is TextBlock heading)
            {
                heading.FontSize = 44;
                heading.FontWeight = FontWeights.Bold;
                heading.TextAlignment = TextAlignment.Left;
            }
            if (HomeHeading.Children[2] is TextBlock subtitle)
            {
                subtitle.Text = "Музыка под твоё настроение";
                subtitle.TextAlignment = TextAlignment.Left;
            }
        }

        // Keep one compact home control in the title bar; the wordmark lives in the rail.
        LogoHome.Content = NightwellIcons.Draw("brand",28,Brushes.White,true);

        // Keep the player's blurred artwork continuous behind its top toolbar and controls.
        PlayerPage.IsVisibleChanged += (_, _) =>
        {
            PlayerAmbientLayer.Visibility = Visibility.Collapsed;
            ViceSunsetBackdrop.Visibility=ViceScrim.Visibility=visualTheme=="vice"&&!PlayerPage.IsVisible?Visibility.Visible:Visibility.Collapsed;
            VicePalmFoliage.Visibility = visualTheme == "vice" &&
                                         PlayerPage.Visibility != Visibility.Visible
                ? Visibility.Visible : Visibility.Collapsed;
        };
        PlayerAmbientLayer.Visibility = Visibility.Collapsed;
        ApplyPlayerVectorIcons();
        SetupIPhoneGestures();
        SetupPageTransitions();
        SetupDesktopRefresh();
        SetupSearchProviders();
        CreatePlaylistDirectory();
        CreateIPhoneLibrary();
        SetupArtistWorkspace();
        CreateQueuePane();
        CreateSettingsPane();
        CreateProfilePane();
        Home.IsVisibleChanged+=(_,_)=>{if(Home.IsVisible)_=RefreshDesktopRecent();RefreshRemoteHandoff();};
        Header.IsVisibleChanged+=(_,_)=>RefreshRemoteHandoff();
        SetupRemoteHandoff();
        foreach(var pane in new FrameworkElement?[]{settingsPane,profilePane,queuePane,desktopSidebar,RemoteContinueBanner,CompactContinueButton})if(pane!=null)pane.IsVisibleChanged+=(_,_)=>{if(pane.IsVisible&&!IsDesignPreview)DesktopMotion.Reveal(pane,220);};
        CreateFamilyPane();
        UpdateSidebarSelection();
    }

    Border CreateSidebar()
    {
        var rail = new Border
        {
            Background = Brushes.Transparent,
            BorderBrush = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            Padding = new Thickness(14, 14, 14, 14)
        };
        var dock = new DockPanel { LastChildFill = true };
        rail.Child = dock;

        var brand = new StackPanel { Margin = new Thickness(8, 0, 0, 16) };
        var mark=NightwellIcons.Draw("brand",32,Brushes.White,true);mark.HorizontalAlignment=HorizontalAlignment.Left;brand.Children.Add(mark);
        brand.Children.Add(new TextBlock { Text = "NIGHTWELL MUSIC", FontSize = 10, FontWeight = FontWeights.SemiBold,
            Foreground = SecondaryText, Margin = new Thickness(0, 2, 0, 0) });
        DockPanel.SetDock(brand, System.Windows.Controls.Dock.Top);
        dock.Children.Add(brand);

        var footer = new StackPanel();
        footer.Children.Add(new Border { Height = 16, Background = Brushes.Transparent, IsHitTestVisible=false });
        AddAction(footer, "⚙", "Настройки", OpenSettingsPane);
        AddAction(footer, "◉", "Профиль", OpenProfilePane);
        DockPanel.SetDock(footer, System.Windows.Controls.Dock.Bottom);
        dock.Children.Add(footer);

        var list = new StackPanel();
        AddSectionTitle(list, "ОБЗОР");
        AddSection(list, "⌂", "Главная");
        AddSection(list, "⌕", "Поиск");
        AddSeparator(list);
        AddSectionTitle(list, "МОЯ МУЗЫКА");
        AddSection(list, "library", "Медиатека");
        AddSection(list, "♡", "Избранное");
        AddSection(list, "♫", "Плейлисты");
        AddSection(list, "↓", "Офлайн");
        var scrolling = new ScrollViewer
        {
            Content = list,
            // Keep mouse-wheel and touch scrolling without the bright scrollbar
            // strip that covered the sidebar on desktop.
            VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
        };
        dock.Children.Add(scrolling);
        return rail;
    }

    void AddSectionTitle(StackPanel list, string text)
    {
        list.Children.Add(new TextBlock
        {
            Text = text, Foreground = SecondaryText, FontSize = 10, FontWeight = FontWeights.SemiBold,
            Margin = new Thickness(8, 6, 0, 6)
        });
    }

    void AddSeparator(StackPanel list)
    {
        list.Children.Add(new Border { Height = 16, Background=Brushes.Transparent, IsHitTestVisible=false });
    }

    Button RailButton(string symbol, string label)
    {
        // A fixed 184px content width clipped menu labels when a scrollbar appeared.
        // The star-sized label shrinks safely while preserving the icon and all actions.
        var contents = new Grid { HorizontalAlignment = HorizontalAlignment.Stretch };
        contents.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(32) });
        contents.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        var icon = NightwellIcons.Draw(NightwellIcons.Symbol(symbol), 21);
        icon.Margin = new Thickness(0, 0, 10, 0);
        icon.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(icon, 0);
        contents.Children.Add(icon);
        var text = new TextBlock
        {
            Text = label, FontSize = 14, VerticalAlignment = VerticalAlignment.Center,
            TextTrimming = TextTrimming.CharacterEllipsis
        };
        Grid.SetColumn(text, 1);
        contents.Children.Add(text);
        return new Button
        {
            Content = contents, Height = 39, MinHeight = 39, Padding = new Thickness(10, 4, 10, 4), HorizontalContentAlignment = HorizontalAlignment.Stretch,
            BorderThickness = new Thickness(0), BorderBrush = Brushes.Transparent,
            Background = Brushes.Transparent, Margin = new Thickness(0, 1, 0, 1),
            Style = (Style)FindResource("QuietButton"), ToolTip = label
        };
    }

    void AddSection(StackPanel list, string symbol, string screenName)
    {
        var button = RailButton(symbol, screenName);
        button.Click += (_, _) => Show(screenName);
        sectionButtons[screenName] = button;
        list.Children.Add(button);
    }

    void AddAction(StackPanel list, string symbol, string title, Action action)
    {
        var button = RailButton(symbol, title);
        button.Click += (_, _) => action();
        list.Children.Add(button);
    }

    void UpdateSidebarSelection()
    {
        UpdateIPhoneTabs();
        foreach (var pair in sectionButtons)
        {
            bool overlay=settingsPane?.Visibility==Visibility.Visible||profilePane?.Visibility==Visibility.Visible||familyPane?.Visibility==Visibility.Visible;
            bool active = !overlay&&(pair.Key == screen || (pair.Key == "Плейлисты" && playlist.Length > 0));
            pair.Value.Background = Brushes.Transparent;
            pair.Value.Foreground = active ? Brushes.White : SecondaryText;
            pair.Value.FontWeight = active ? FontWeights.SemiBold : FontWeights.Normal;
            pair.Value.BorderBrush = Brushes.Transparent;
        }
    }

    void ToggleDesktopSidebar()
    {
        if (desktopSidebar == null || sidebarColumn == null) return;
        sidebarWanted = desktopSidebar.Visibility != Visibility.Visible;
        ApplyDesktopSizing();
    }

    void HideSidebarForBackground()
    {
        if (desktopSidebar == null || sidebarColumn == null) return;
        sidebarBeforeBackground = desktopSidebar.Visibility == Visibility.Visible;
        desktopSidebar.Visibility = Visibility.Collapsed;
        sidebarColumn.Width = new GridLength(0);
    }

    void RestoreSidebarAfterBackground()
    {
        if (desktopSidebar == null || sidebarColumn == null) return;
        desktopSidebar.Visibility = sidebarBeforeBackground ? Visibility.Visible : Visibility.Collapsed;
        sidebarColumn.Width = new GridLength(sidebarBeforeBackground ? 224 : 0);
    }

    bool HandleDesktopEscape()
    {
        if ((settingsPane?.Visibility == Visibility.Visible) ||
            (profilePane?.Visibility == Visibility.Visible) ||
            (familyPane?.Visibility == Visibility.Visible) ||
            (queuePane?.Visibility == Visibility.Visible))
        {
            CloseDesktopPanes();
            return true;
        }
        if (playlist.Length > 0 && PlayerPage.Visibility != Visibility.Visible)
        {
            Show("Плейлисты");
            return true;
        }
        return false;
    }

    async void LyricsButtonClick(object sender, RoutedEventArgs e)
    {
        if (Current != null) { if(LyricsPanel.Visibility==Visibility.Visible&&!desktopKaraoke){CloseLyricsClick(sender,e);return;} SetKaraoke(false); await Guard(() => Lyrics(Current)); }
    }

    DataTemplate CreateMediaRowTemplate(string titlePath, string? detailPath)
    {
        var template = new DataTemplate();
        var row = new FrameworkElementFactory(typeof(StackPanel));
        row.SetValue(StackPanel.OrientationProperty, Orientation.Horizontal);
        row.SetValue(FrameworkElement.MarginProperty, new Thickness(4, 5, 4, 5));
        row.SetValue(FrameworkElement.MinHeightProperty, 52.0);

        var badge = new FrameworkElementFactory(typeof(Border));
        badge.SetValue(FrameworkElement.WidthProperty, 44.0);
        badge.SetValue(FrameworkElement.HeightProperty, 44.0);
        badge.SetValue(Border.CornerRadiusProperty, new CornerRadius(12));
        badge.SetValue(Border.BackgroundProperty, Brushes.Transparent);
        var overlay = new FrameworkElementFactory(typeof(Grid));
        var symbol = new FrameworkElementFactory(typeof(System.Windows.Shapes.Path));
        symbol.SetValue(System.Windows.Shapes.Path.DataProperty, NightwellIcons.GeometryFor("playlist"));
        symbol.SetValue(System.Windows.Shapes.Path.StrokeProperty, Brushes.White);
        symbol.SetValue(System.Windows.Shapes.Path.StrokeThicknessProperty, 1.75);
        symbol.SetValue(FrameworkElement.WidthProperty, 24.0);
        symbol.SetValue(FrameworkElement.HeightProperty, 24.0);
        symbol.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Center);
        symbol.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
        overlay.AppendChild(symbol);
        var artwork = new FrameworkElementFactory(typeof(NativeArtworkView));
        artwork.SetValue(FrameworkElement.WidthProperty, 42.0);
        artwork.SetValue(FrameworkElement.HeightProperty, 42.0);
        artwork.SetValue(UIElement.ClipProperty, new RectangleGeometry(new Rect(0, 0, 42, 42), 11, 11));
        overlay.AppendChild(artwork);
        badge.AppendChild(overlay);
        row.AppendChild(badge);

        var labels = new FrameworkElementFactory(typeof(StackPanel));
        labels.SetValue(FrameworkElement.MarginProperty, new Thickness(13, 4, 0, 0));
        labels.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
        var title = new FrameworkElementFactory(typeof(TextBlock));
        title.SetBinding(TextBlock.TextProperty, new Binding(titlePath));
        title.SetValue(TextBlock.FontSizeProperty, 15.0);
        title.SetValue(TextBlock.FontWeightProperty, FontWeights.SemiBold);
        labels.AppendChild(title);
        var detail = new FrameworkElementFactory(typeof(TextBlock));
        if (detailPath != null) detail.SetBinding(TextBlock.TextProperty, new Binding(detailPath));
        else detail.SetValue(TextBlock.TextProperty, "Открыть плейлист");
        detail.SetValue(TextBlock.ForegroundProperty, SecondaryText);
        detail.SetValue(TextBlock.FontSizeProperty, 12.0);
        detail.SetValue(FrameworkElement.MarginProperty, new Thickness(0, 4, 0, 0));
        labels.AppendChild(detail);
        row.AppendChild(labels);
        template.VisualTree = row;
        return template;
    }

    void CreatePlaylistDirectory()
    {
        if (Library.Children.OfType<Grid>().FirstOrDefault(g => Grid.GetRow(g) == 2) is not Grid tracksArea)
            return;
        playlistDirectory = new ListBox
        {
            Visibility = Visibility.Collapsed,
            Background = Brushes.Transparent,
            BorderThickness = new Thickness(0),
            ItemTemplate = CreateMediaRowTemplate("name", null),
            FontSize = 17,
            Padding = new Thickness(0),
            ToolTip = "Один щелчок открывает плейлист"
        };
        playlistDirectory.MouseLeftButtonUp += async (_, e) =>
        {
            if (e.ClickCount==1&&DesktopMotion.ClickedItem(playlistDirectory,e.OriginalSource) is Playlist chosen) await OpenPlaylistAsync(chosen);
        };
        playlistDirectory.PreviewMouseRightButtonUp += (_, e) =>
        {
            if (DesktopMotion.ClickedItem(playlistDirectory,e.OriginalSource) is not Playlist chosen) return;
            var menu = new ContextMenu();
            AddPlaylistManagementActions(menu,chosen);
            menu.PlacementTarget=playlistDirectory;
            menu.Placement=System.Windows.Controls.Primitives.PlacementMode.MousePoint;
            menu.IsOpen=true;
            e.Handled=true;
        };
        Panel.SetZIndex(playlistDirectory, 5);
        tracksArea.Children.Add(playlistDirectory);

        libraryBackButton = new Button
        {
            Content = NightwellIcons.Draw("back", 21), Style = (Style)FindResource("IconButton"),
            Visibility = Visibility.Collapsed, ToolTip = "Назад к плейлистам", Margin = new Thickness(0, 0, 9, 0)
        };
        libraryBackButton.Click += (_, _) => {if(screen=="Исполнитель")ReturnFromArtist();else if(screen=="Исполнители")Show("Медиатека");else Show("Плейлисты");};
        if (Library.Children.OfType<Grid>().FirstOrDefault(g => Grid.GetRow(g) == 0) is Grid headingArea)
        {
            if (headingArea.ColumnDefinitions.Count == 2)
            {
                headingArea.ColumnDefinitions.Insert(0, new ColumnDefinition { Width = GridLength.Auto });
                foreach (UIElement child in headingArea.Children)
                    if (Grid.GetColumn(child) > 0 || child != libraryBackButton)
                        Grid.SetColumn(child, Grid.GetColumn(child) + 1);
            }
            Grid.SetColumn(libraryBackButton, 0);
            headingArea.Children.Add(libraryBackButton);
        }
    }

    async Task OpenPlaylistAsync(Playlist chosen)
    {
        CloseDesktopPanes();
        UpdateArtistWorkspace(chosen.name);
        UpdateIPhoneLibrary(chosen.name);
        AnimateNavigation(chosen.name);
        playlist = chosen.id;
        screen = chosen.name;
        Home.Visibility = Visibility.Collapsed;
        Library.Visibility = Visibility.Visible;
        PlayerPage.Visibility = Visibility.Collapsed;
        Dock.Visibility = Visibility.Visible;
        Ribbon.Visibility = Visibility.Visible;
        Ribbon.EdgeOnly = true;
        shown = [];
        Tracks.ItemsSource = shown;
        Heading.Text = chosen.name;
        LibraryEyebrow.Text = "ПЛЕЙЛИСТ";
        SearchOptions.Visibility = Visibility.Collapsed;
        CollectionActions.Visibility = Visibility.Visible;
        CollectionActions.ToolTip = "Действия с плейлистом";
        if (playlistDirectory != null) playlistDirectory.Visibility = Visibility.Collapsed;
        Tracks.Visibility=Visibility.Visible;
        if (libraryBackButton != null) libraryBackButton.Visibility = Visibility.Visible;
        UpdateSidebarSelection();
        await Guard(async () =>
        {
            var result = await api.Request("api/playlists/" + chosen.id + "/tracks");
            if (playlist != chosen.id) return;
            shown = OrderedPlaylist(ParseTracks(result),chosen.id);
            Tracks.ItemsSource = shown;
        });
    }

    void AfterDesktopNavigation(string next)
    {
        CloseDesktopPanes();
        UpdateIPhoneLibrary(next);
        UpdateArtistWorkspace(next);
        AnimateNavigation(next);
        if (playlistDirectory != null)
        {
            Tracks.Visibility=next=="Плейлисты"||next=="Медиатека"||next=="Исполнители"?Visibility.Collapsed:Visibility.Visible;
            if(EmptyStateTitle.Parent is StackPanel empty&&next=="Плейлисты")empty.Visibility=Visibility.Collapsed;
            playlistDirectory.Visibility = next == "Плейлисты" ? Visibility.Visible : Visibility.Collapsed;
            if (next == "Плейлисты") playlistDirectory.ItemsSource = playlists.ToList();
        }
        if (libraryBackButton != null)
            libraryBackButton.Visibility = playlist.Length > 0||next is "Исполнитель" or "Исполнители" ? Visibility.Visible : Visibility.Collapsed;
        LibraryCount.Visibility = next is "Плейлисты" or "Медиатека" or "Исполнители" or "Исполнитель" ? Visibility.Collapsed : Visibility.Visible;
        if (next == "Плейлисты")
        {
            CollectionActions.Content = NightwellIcons.Draw("more", 20);
            CollectionActions.ToolTip = "Действия с плейлистами";
        }
        else
        {
            CollectionActions.Content = NightwellIcons.Draw("more", 20);
            CollectionActions.ToolTip = "Действия с коллекцией";
        }
        UpdateSidebarSelection();
    }

    void AddPlaylistManagementActions(ContextMenu menu, Playlist chosen)
    {
        if (string.IsNullOrEmpty(account) || !playlists.Any(p => p.id == chosen.id)) return;
        var rename = new MenuItem { Header = "Переименовать" };
        rename.Click += (_, _) => ManagePlaylist(chosen, false);
        menu.Items.Add(rename);
        var delete = new MenuItem { Header = "Удалить плейлист" };
        delete.Click += (_, _) => ManagePlaylist(chosen, true);
        menu.Items.Add(delete);
    }

    readonly HashSet<string> playlistManagementPending = new();
    void ManagePlaylist(Playlist chosen, bool delete)
    {
        var client = api;
        string owner = account, id = chosen.id;
        string key = client.Origin.AbsoluteUri + "|" + owner + "|" + id;
        bool CurrentAccount() => account == owner && ReferenceEquals(api, client) && owner.Length > 0;
        if (!CurrentAccount() || playlistManagementPending.Contains(key) || !playlists.Any(p => p.id == id)) return;

        string title = delete ? "Удалить плейлист?" : "Переименовать плейлист";
        var panel = new StackPanel();
        panel.Children.Add(Label(title));
        var input = new TextBox { Text = chosen.name, Margin = new Thickness(0, 10, 0, 10), MaxLength = 160 };
        if (delete) panel.Children.Add(new TextBlock {
            Text = "Плейлист «" + chosen.name + "» будет удалён из аккаунта.",
            TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 10, 0, 12)
        });
        else {
            panel.Children.Add(input);
            input.SelectAll();
        }
        var error = new TextBlock { TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 4, 0, 8) };
        panel.Children.Add(error);
        var actions = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
        var cancel = new Button { Content = "Отмена", Margin = new Thickness(0, 0, 10, 0), Padding = new Thickness(12, 8, 12, 8) };
        var save = new Button { Content = delete ? "Удалить" : "Сохранить", Style = (Style)FindResource("PrimaryButton"), Padding = new Thickness(12, 8, 12, 8) };
        actions.Children.Add(cancel); actions.Children.Add(save); panel.Children.Add(actions);
        var window = Sheet(title, panel, 370);
        cancel.Click += (_, _) => window.Close();
        save.Click += async (_, _) =>
        {
            if (!CurrentAccount()) { window.Close(); return; }
            string name = input.Text.Trim();
            if (!delete) {
                int count = 0;
                foreach (var rune in name.EnumerateRunes()) count++;
                if (count < 1 || count > 80) {
                    error.Text = "Название должно содержать от 1 до 80 символов";
                    return;
                }
            }
            if (!playlistManagementPending.Add(key)) return;
            save.IsEnabled = false; cancel.IsEnabled = false; error.Text = "";
            try
            {
                string path = "api/playlists/" + Uri.EscapeDataString(id);
                var result = await client.Request(path, delete ? "DELETE" : "PATCH", delete ? null : new { name });
                if (!CurrentAccount()) { window.Close(); return; }
                if (!delete && (!result.TryGetProperty("id", out var returnedId) || returnedId.GetString() != id ||
                    !result.TryGetProperty("name", out var returnedName) || string.IsNullOrWhiteSpace(returnedName.GetString())))
                    throw new System.IO.IOException("Сервер не подтвердил переименование");
                libraryLoadGeneration++;
                bool wasOpen = playlist == id;
                if (delete) playlists.RemoveAll(p => p.id == id);
                else {
                    string confirmedName = result.GetProperty("name").GetString()!;
                    playlists = playlists.Select(p => p.id == id ? p with { name = confirmedName } : p).ToList();
                }
                if (wasOpen && delete) Show("Плейлисты");
                else if (wasOpen) {
                    var updated = playlists.FirstOrDefault(p => p.id == id);
                    if (updated != null) {
                        screen = updated.name;
                        Heading.Text = updated.name;
                        AnimateNavigation(updated.name);
                    }
                }
                else if (screen == "Плейлисты" && playlistDirectory != null) playlistDirectory.ItemsSource = playlists.ToList();
                var snapshot = new LibrarySnapshot(LibraryScope(owner), DateTimeOffset.UtcNow, catalog.ToList(), likeOrder.ToList(), playlists.ToList());
                await Task.Run(() => WriteLibrarySnapshot(snapshot));
                window.Close();
                Status.Text = delete ? "Плейлист удалён" : "Название обновлено";
            }
            catch (Exception ex) { if (CurrentAccount()) error.Text = ex.Message; }
            finally {
                playlistManagementPending.Remove(key);
                save.IsEnabled = true; cancel.IsEnabled = true;
            }
        };
        if (!delete) input.Focus();
    }

    void CreatePlaylistFromDirectory()
    {
        Prompt("Новый плейлист", "Название", async name =>
        {
            if (string.IsNullOrWhiteSpace(name)) return;
            await api.Request("api/playlists", "POST", new { name });
            await LoadAccount();
            Show("Плейлисты");
        });
    }

    void CreateQueuePane()
    {
        queueList = new ListBox { ItemTemplate = Tracks.ItemTemplate, FontSize = 14, Background = Brushes.Transparent };
        queueList.MouseLeftButtonUp += async (_, e) =>
        {
            if (e.ClickCount!=1||DesktopMotion.ClickedItem(queueList,e.OriginalSource) is not Track selected) return;
            if (roomCode.Length > 0) await Guard(() => RoomCommand("track", selected.id));
            else
            {
                int target = queue.FindIndex(t => t.id == selected.id);
                if (target < 0) return;
                index = target;
                PlayCurrent();
            }
        };
        var panelContent = new Grid{Margin=new Thickness(0,0,0,12)};
        panelContent.ColumnDefinitions.Add(new ColumnDefinition());panelContent.ColumnDefinitions.Add(new ColumnDefinition{Width=GridLength.Auto});
        var titles=new StackPanel{VerticalAlignment=VerticalAlignment.Center};titles.Children.Add(new TextBlock { Text = "Очередь", FontSize = 23, FontWeight = FontWeights.SemiBold });
        queueSummary = new TextBlock { Foreground = SecondaryText, Margin = new Thickness(0,4,0,0) };titles.Children.Add(queueSummary);panelContent.Children.Add(titles);
        queuePane = new Border { Background = RailBackground, CornerRadius = new CornerRadius(12),
            BorderBrush = Brushes.Transparent, BorderThickness = new Thickness(0),
            Padding = new Thickness(12), Width = 360, Margin = new Thickness(12,4,16,8), HorizontalAlignment = HorizontalAlignment.Right,
            Visibility = Visibility.Collapsed };
        var grid = new Grid();
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        var close=new Button { Content=NightwellIcons.Draw("close",20),Style=(Style)FindResource("IconButton"),ToolTip="Закрыть очередь" };Grid.SetColumn(close,1);panelContent.Children.Add(close);close.Click+=(_,_)=>ToggleDesktopQueue(false);
        grid.Children.Add(panelContent);
        Grid.SetRow(queueList, 1);
        grid.Children.Add(queueList);
        queuePane.Child = grid;
        AddDesktopOverlay(queuePane, 50);
        Grid.SetRow(queuePane,1);Grid.SetRowSpan(queuePane,1);
    }

    void ToggleDesktopQueue(bool? show = null)
    {
        if (queuePane == null || queueList == null) return;
        bool visible = show ?? queuePane.Visibility != Visibility.Visible;
        if (visible) CloseDesktopPanes();
        queuePane.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
        ApplyQueueSpace();
        if (!visible) return;
        queueList.ItemsSource = queue.ToList();
        if (queueSummary != null) queueSummary.Text = queue.Count + " треков";
    }

    Border MakeWorkspacePane(string title, out StackPanel contents)
    {
        var frame = new Border { Background = Brushes.Transparent, BorderThickness = new Thickness(0), Margin=new Thickness(12,4,12,8),
            Padding = new Thickness(24, 16, 24, 16), Visibility = Visibility.Collapsed };
        var grid = new Grid();
        grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        grid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        var top = new DockPanel { Margin = new Thickness(0, 0, 0, 16) };
        var done = new Button { Content = NightwellIcons.Draw("close",20), Style = (Style)FindResource("IconButton"), ToolTip="Закрыть раздел" };
        done.Click += (_, _) => CloseDesktopPanes();
        DockPanel.SetDock(done, System.Windows.Controls.Dock.Right);
        top.Children.Add(done);
        top.Children.Add(new TextBlock { Text = title, FontSize = 29, FontWeight = FontWeights.Bold,
            VerticalAlignment = VerticalAlignment.Center });
        grid.Children.Add(top);

        contents = new StackPanel { MaxWidth = 1000, HorizontalAlignment = HorizontalAlignment.Stretch };
        var scroll = new ScrollViewer { Content = contents, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        Grid.SetRow(scroll, 1);
        grid.Children.Add(scroll);
        frame.Child = grid;
        AddDesktopOverlay(frame, 65);
        Grid.SetRow(frame,1);Grid.SetRowSpan(frame,2);
        return frame;
    }

    void AddDesktopOverlay(Border element, int layer)
    {
        if (desktopWorkspace == null) return;
        Grid.SetRow(element, 0);
        Grid.SetRowSpan(element, 4);
        Panel.SetZIndex(element, layer);
        desktopWorkspace.Children.Add(element);
    }

    void CloseDesktopPanes()
    {
        if(DesktopContentArea!=null)DesktopContentArea.Visibility=Visibility.Visible;
        if (settingsPane != null) settingsPane.Visibility = Visibility.Collapsed;
        if (profilePane != null) profilePane.Visibility = Visibility.Collapsed;
        if (familyPane != null) familyPane.Visibility = Visibility.Collapsed;
        if (queuePane != null) queuePane.Visibility = Visibility.Collapsed;
        ApplyQueueSpace();UpdateSidebarSelection();
    }

    void ShowDesktopPane(Border? selected)
    {
        CloseDesktopPanes();
        if (selected != null){DesktopContentArea.Visibility=Visibility.Hidden;selected.Visibility=Visibility.Visible;UpdateSidebarSelection();}
    }

    void CreateSettingsPane()
    {
        settingsPane = MakeWorkspacePane("Настройки", out var content);
        content.Children.Add(SectionLabel("ОФОРМЛЕНИЕ"));
        var visualThemeCard = new StackPanel();
        visualThemeCard.Children.Add(new TextBlock
        {
            Text = "Тема оформления", FontSize = 15, FontWeight = FontWeights.SemiBold,
            Margin = new Thickness(0, 0, 0, 9)
        });
        visualThemeCard.Children.Add(CreateVisualThemeSelector());
        visualThemeCard.Children.Add(TerminalSettingsPanel());
        visualThemeCard.Children.Add(new TextBlock
        {
            Text = "Тема применяется ко всем разделам, включая окна и меню.",
            TextWrapping = TextWrapping.Wrap, Foreground = SecondaryText,
            FontSize = 12, Margin = new Thickness(0, 10, 0, 4)
        });
        content.Children.Add(SettingsCard(visualThemeCard));
        content.Children.Add(SectionLabel("ВОСПРОИЗВЕДЕНИЕ"));
        var playback = new StackPanel();
        transitionText = new TextBlock();
        transitionControl = new Slider { Minimum = 0, Maximum = 5, TickFrequency = .1,
            IsSnapToTickEnabled = true, Margin = new Thickness(0, 8, 0, 20) };
        transitionControl.ValueChanged += (_, _) =>
        {
            if (!settingsReady) return;
            transition = transitionControl.Value;
            if (transitionText != null) transitionText.Text = $"Переход между треками · {transition:0.0} с";
            SaveSettings();
        };
        normalizationText = new TextBlock();
        normalizationControl = new Slider { Minimum = 0, Maximum = 100, TickFrequency = 10,
            IsSnapToTickEnabled = true, Margin = new Thickness(0, 8, 0, 8) };
        normalizationControl.ValueChanged += (_, _) =>
        {
            if (!settingsReady) return;
            normalization = (int)normalizationControl.Value;
            if (normalizationText != null) normalizationText.Text = $"Одинаковая громкость · {normalization}%";
            SaveSettings();
        };
        playback.Children.Add(transitionText);
        playback.Children.Add(transitionControl);
        playback.Children.Add(normalizationText);
        playback.Children.Add(normalizationControl);
        playback.Children.Add(new TextBlock { Text = "Для применения выравнивания громкости перезапусти приложение.",
            TextWrapping = TextWrapping.Wrap, Foreground = SecondaryText, FontSize = 12 });
        var eq=RailButton("☷","Эквалайзер");eq.Click+=(_,_)=>OpenEqualizer();playback.Children.Add(eq);
        AddCatalogExplicitPreference(playback);
        var qualityButton=RailButton("☷","Качество аудио");qualityButton.Click+=(_,_)=>QualityMenu(qualityButton);playback.Children.Add(qualityButton);
        content.Children.Add(SettingsCard(playback));
        content.Children.Add(SectionLabel("МЕДИАТЕКА"));
        var library = new StackPanel();
        autoDownloadsControl = new CheckBox { Content = "Автозагрузка избранного" };
        autoDownloadsControl.Click += (_, _) =>
        {
            if (!settingsReady) return;
            autoDownload = autoDownloadsControl.IsChecked == true;
            SaveMobileSettings();
        };
        syncedLyricsControl = new CheckBox { Content = "Текст в такт" };
        syncedLyricsControl.Click += (_, _) =>
        {
            if (!settingsReady) return;
            syncLyrics = syncedLyricsControl.IsChecked == true;
            renderedLyric = int.MinValue;
            SaveMobileSettings();
        };
        library.Children.Add(autoDownloadsControl);
        library.Children.Add(syncedLyricsControl);
        content.Children.Add(SettingsCard(library));
        AddDesktopLyricsSettings(content);
        content.Children.Add(SectionLabel("ТВОЙ РИТМ"));
        var taste = RailButton("☷", "Настроить подборку");
        taste.Click += (_, _) => _ = Guard(TasteSettings);
        content.Children.Add(taste);

    }

    TextBlock SectionLabel(string title) => new() { Text = title, FontSize = 11,
        Foreground = SecondaryText, FontWeight = FontWeights.SemiBold, Margin = new Thickness(2, 20, 0, 12) };

    void OpenSettingsPane()
    {
        settingsReady = false;
        if (transitionControl != null) transitionControl.Value = transition;
        if (normalizationControl != null) normalizationControl.Value = normalization;
        if (transitionText != null) transitionText.Text = $"Переход между треками · {transition:0.0} с";
        if (normalizationText != null) normalizationText.Text = $"Одинаковая громкость · {normalization}%";
        if (autoDownloadsControl != null) autoDownloadsControl.IsChecked = autoDownload;
        if (syncedLyricsControl != null) syncedLyricsControl.IsChecked = syncLyrics;
        settingsReady = true;
        ShowDesktopPane(settingsPane);
    }

    void CreateProfilePane()
    {
        profilePane = MakeWorkspacePane("Профиль", out var content);
        var identityHeader=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,12,0,28)};
        var mark=NightwellIcons.Draw("brand",64,Brushes.White,true);mark.Margin=new Thickness(0,0,24,0);identityHeader.Children.Add(mark);
        var details=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
        details.Children.Add(new TextBlock{Text="Твой аккаунт",FontSize=30,FontWeight=FontWeights.SemiBold});
        accountSummary=new TextBlock{Foreground=SecondaryText,FontSize=14,Margin=new Thickness(0,6,0,0)};
        details.Children.Add(accountSummary);identityHeader.Children.Add(details);content.Children.Add(identityHeader);
        content.Children.Add(SectionLabel("АККАУНТ"));
        signInButton = RailButton("◉", "Войти или зарегистрироваться");
        signInButton.Click += (_, _) => Login();
        content.Children.Add(signInButton);
        signOutButton = RailButton("↗", "Выйти из аккаунта");
        signOutButton.Click += async (_, _) =>
        {
            await Guard(async () =>
            {
                await api.Request("api/logout", "POST");
                InvalidateLibraryLoad();
                api.Clear();
                await AudioCommand(() => player.Stop());
                roomCode = "";
                roomCancellation?.Cancel();
                ResetOfflineRhythm();queue = [];
                catalog = [];
                likes = [];
                playlists = [];
                account = "";
                StopDeviceSync();
                Show("Главная");
            });
        };
        var actions=new System.Windows.Controls.Primitives.UniformGrid{Columns=2,Margin=new Thickness(0,8,0,20)};
        content.Children.Add(actions);content.SizeChanged+=(_,_)=>actions.Columns=content.ActualWidth<550?1:2;
        actions.Children.Add(ProfileAction("devices","Устройства и семья","Управление подключениями",OpenFamilyPane));
        actions.Children.Add(ProfileAction("identity","Music Identity","Твоя музыкальная статистика",OpenMusicIdentity));
        actions.Children.Add(ProfileAction("history","История","Недавно прослушанное",OpenHistory));
        actions.Children.Add(ProfileAction("upload","Перенос музыки","Импорт из других сервисов",NativeTransfer));
        actions.Children.Add(ProfileAction("premium","Nightwell Premium","Подписка и возможности",OpenPremiumPane));
        actions.Children.Add(ProfileAction("together","Слушать вместе","Совместное воспроизведение",TogetherWindow));
        content.Children.Add(signOutButton);
    }

    void OpenProfilePane()
    {
        if (accountSummary != null) accountSummary.Text = account.Length > 0 ? "Аккаунт подключён" : "Войди, чтобы синхронизировать музыку";
        if (signInButton != null) signInButton.Visibility = account.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        if (signOutButton != null) signOutButton.Visibility = account.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        ShowDesktopPane(profilePane);
    }

    void OpenPremiumPane()
    {
        var panel = new StackPanel();
        panel.Children.Add(Label("Nightwell Premium"));
        var state = new TextBlock { Text = "Проверяем подписку…",
            TextWrapping = TextWrapping.Wrap, Foreground = SecondaryText, Margin = new Thickness(0, 12, 0, 16) };
        panel.Children.Add(state);
        var premiumWindow = Sheet("Premium", panel, 330);
        _ = Guard(async () =>
        {
            if (account.Length == 0) { state.Text = "Войди в аккаунт, чтобы проверить подписку."; return; }
            var value = await api.Request("api/premium/me");
            bool active = value.TryGetProperty("premium", out var premium) && premium.GetBoolean();
            if (premiumWindow.IsVisible) state.Text = active ? "Подписка активна" : "Подписка не активна";
        });
    }
}
