using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;

namespace Nightwell.Native;

/// <summary>Single consistent stroke-based icon family; independent of OS icon fonts.</summary>
internal static class NightwellIcons
{
    static readonly Brush DefaultStroke = new SolidColorBrush(Color.FromRgb(231, 232, 235));
    internal static Path Draw(string kind, double size = 20, Brush? stroke = null, bool filled = false)
    {
        var geometry = new GeometryGroup { Transform = new ScaleTransform(size/24.0,size/24.0), Children = new GeometryCollection { GeometryFor(kind) } };
        var path = new Path
        {
            Data = geometry,
            Stroke = stroke ?? DefaultStroke,
            StrokeThickness = (kind == "more" ? 3.2 : kind is "play" or "pause" ? 1.4 : 1.9) * size/24.0,
            StrokeStartLineCap = PenLineCap.Round,
            StrokeEndLineCap = PenLineCap.Round,
            StrokeLineJoin = PenLineJoin.Round,
            Stretch = Stretch.None,
            Width = size,
            Height = size,
            Fill = filled || kind == "pause" ? (stroke ?? DefaultStroke) : Brushes.Transparent,
            SnapsToDevicePixels = true
        };
        if(stroke==null||ReferenceEquals(stroke,Brushes.White)){path.SetResourceReference(Shape.StrokeProperty,"TextBrush");if(filled||kind=="pause")path.SetResourceReference(Shape.FillProperty,"TextBrush");}
        return path;
    }

    internal static Geometry GeometryFor(string kind)
    {
        string data=kind switch
        {
            "brand" => "M4,20 V4 H7 L17,15 V4 H20 V20 H17 L7,9 V20 Z",
            "minimize" => "M5,15 H19",
            "maximize" => "M6,6 H18 V18 H6 Z",
            "restore" => "M9,5 H19 V15 M5,9 H15 V19 H5 Z",
            "close" => "M6,6 L18,18 M18,6 L6,18",
            "home" => "M4,11 L12,4 L20,11 V19 Q20,20 19,20 H15 V14 H9 V20 H5 Q4,20 4,19 Z",
            "search" => "M16.2,16.2 L20,20 M10.5,4.5 A6,6 0 1 1 10.5,16.5 A6,6 0 1 1 10.5,4.5 Z",
            "library" => "M4,5 H8 V19 H4 Z M11,5 H15 V19 H11 Z M18,5 L21,18",
            "history" => "M5,8 A8,8 0 1 1 4,15 M5,3 V8 H10 M12,7 V12 L16,14",
            "identity" => "M4,18 V14 M8,18 V9 M12,18 V5 M16,18 V11 M20,18 V7",
            "heart" => "M12,20 L5,13 Q1,9 5,6 Q8,3 12,7 Q16,3 19,6 Q23,9 19,13 Z",
            "playlist" => "M4,6 H16 M4,10 H16 M4,14 H11 M4,18 H10 M16,16 V10 L21,9 V15 M16,16 A2.5,1.8 0 1 0 16,19 A2.5,1.8 0 0 0 16,16 M21,15 A2.5,1.8 0 1 0 21,18 A2.5,1.8 0 0 0 21,15",
            "download" => "M12,4 V15 M7,10 L12,15 L17,10 M4,16 V20 H20 V16",
            "together" => "M8,5 A3,3 0 1 0 8.01,5 Z M16,6 A2.5,2.5 0 1 0 16.01,6 Z M3,19 V17 Q3,12 8,12 Q13,12 13,17 V19 M16,13 Q21,13 21,17 V19",
            "continue" => "M5,5 V19 M9,12 H20 M15,7 L20,12 L15,17",
            "sliders" => "M4,6 H8 M12,6 H20 M4,12 H14 M18,12 H20 M4,18 H6 M10,18 H20 M8,4 H12 V8 H8 Z M14,10 H18 V14 H14 Z M6,16 H10 V20 H6 Z",
            "sparkle" => "M11,3 Q12,9 18,11 Q12,12 11,19 Q10,12 4,11 Q10,9 11,3 Z M19,3 V7 M17,5 H21 M19,16 V20 M17,18 H21",
            "upload" => "M12,16 V4 M7,9 L12,4 L17,9 M4,15 V20 H20 V15",
            "premium" => "M4,8 L8,12 L12,5 L16,12 L20,8 L18,19 H6 Z",
            "settings" => "M9,4 H15 L16,7 L19,8 L21,12 L19,16 L16,17 L15,20 H9 L8,17 L5,16 L3,12 L5,8 L8,7 Z M12,9 A3,3 0 1 0 12.01,9 Z",
            "user" => "M12,4 A4,4 0 1 0 12,12 A4,4 0 1 0 12,4 Z M4,20 V18 Q4,13 12,13 Q20,13 20,18 V20",
            "devices" => "M3,5 H16 V15 H3 Z M6,19 H13 M9.5,15 V19 M17,9 H21 V20 H17 Z",
            "sidebar" => "M4,5 H20 V19 H4 Z M9,5 V19 M6,8 H7 M6,11 H7 M6,14 H7",
            "family" => "M7,4 A3,3 0 1 0 7.01,4 Z M17,4 A3,3 0 1 0 17.01,4 Z M2,19 V17 Q2,12 7,12 Q12,12 12,17 V19 M12,19 V17 Q12,12 17,12 Q22,12 22,17 V19",
            "logout" => "M10,4 H4 V20 H10 M9,12 H20 M15,7 L20,12 L15,17",
            "play" => "M8,4 Q7,4 7,6 V18 Q7,20 9,19 L20,13 Q22,12 20,11 L9,5 Z",
            "pause" => "M6,4 H10 V20 H6 Z M14,4 H18 V20 H14 Z",
            "previous" => "M5,5 V19 M19,5 L8,12 L19,19 Z",
            "next" => "M19,5 V19 M5,5 L16,12 L5,19 Z",
            "shuffle" => "M3,6 H6 Q10,6 13,12 Q16,18 19,18 H21 M17,14 L21,18 L17,22 M3,18 H6 Q9,18 11,14 M14,9 Q16,6 19,6 H21 M17,2 L21,6 L17,10",
            "repeat" => "M17,3 L21,7 L17,11 M21,7 H7 Q4,7 4,10 V12 M7,21 L3,17 L7,13 M3,17 H17 Q20,17 20,14 V12",
            "volume" => "M4,9 H8 L13,5 V19 L8,15 H4 Z M16,9 Q20,12 16,15 M19,6 Q25,12 19,18",
            "lyrics" => "M4,5 H20 V16 H12 L7,20 V16 H4 Z M8,9 H16 M8,12 H14",
            "queue" => "M4,5 H20 M4,10 H20 M4,15 H11 M15,14 L20,17 L15,20 Z",
            "back" => "M14,5 L7,12 L14,19 M7,12 H21",
            "down" => "M5,9 L12,16 L19,9",
            "more" => "M5,12 H5.1 M12,12 H12.1 M19,12 H19.1",
            "music" => "M10,17 V5 L20,3 V14 M10,8 L20,6 M10,17 A3,2 0 1 0 10,20 A3,2 0 0 0 10,17 M20,14 A3,2 0 1 0 20,17 A3,2 0 0 0 20,14",
            "check" => "M5,12 L10,17 L19,7",
            "plus" => "M12,5 V19 M5,12 H19",
            "minus" => "M5,12 H19",
            "folder" => "M3,6 H10 L12,8 H21 V19 H3 Z",
            "file" => "M6,3 H14 L19,8 V21 H6 Z M14,3 V8 H19",
            _ => "M10,17 V5 L20,3 V14 M10,8 L20,6 M10,17 A3,2 0 1 0 10,20 A3,2 0 0 0 10,17 M20,14 A3,2 0 1 0 20,17 A3,2 0 0 0 20,14"
        };
        var geometry=Geometry.Parse(data);geometry.Freeze();return geometry;
    }
    internal static string Symbol(string symbol) => symbol switch
    {
        "⌂" => "home", "⌕" => "search", "♡" => "heart", "♫" => "playlist",
        "↓" => "download", "♬" => "together", "◷" => "continue", "☷" => "sliders",
        "✧" => "sparkle", "⇩" => "upload", "◇" => "premium",
        "⚙" => "settings", "◉" => "user", "library" => "library", "identity" => "identity", "history" => "history", "devices" => "devices", "lyrics" => "lyrics", "↗" => "logout", "‹" => "back",
        _ => "music"
    };
}

public partial class MainWindow
{
    void SetPlayVector(Button button, bool playing)
    {
        string state = playing ? "pause" : "play";
        if (button.Content is Path && Equals(button.Tag, state)) return;
        button.Content = NightwellIcons.Draw(state, button == HomePlay ? 33 : button == MiniPlay ? 23 : 29,
            Brushes.White, state == "play");
        button.Tag = state;
        if(button.Content is FrameworkElement glyph&&button.IsLoaded&&!IsDesignPreview)DesktopMotion.Reveal(glyph,150);
    }

    bool? lastHeartVector;
    void SetHeartVector(bool active)
    {
        if(lastHeartVector==active && FullLike.Content is Path && MiniLike.Content is Path)return;
        lastHeartVector=active;
        var color = active ? Brushes.White : (Brush)FindResource("TextBrush");
        FullLike.Content = NightwellIcons.Draw("heart", 22, color, active);
        MiniLike.Content = NightwellIcons.Draw("heart", 22, color, active);
    }

    void ApplyPlayerVectorIcons()
    {
        SetPlayVector(HomePlay, false);
        SetPlayVector(FullPlay, false);
        SetPlayVector(MiniPlay, false);
        SetHeartVector(false);
        ShuffleButton.Content = NightwellIcons.Draw("shuffle", 21);
        RepeatButton.Content = NightwellIcons.Draw("repeat", 21);
        NavigationMenu.Content = NightwellIcons.Draw("sidebar", 21);
        ProfileHeaderButton.Content=NightwellIcons.Draw("user",21);
        TrackSoundButton.Content=NightwellIcons.Draw("sliders",21);
        MiniQueueButton.Content=NightwellIcons.Draw("queue",20);
        SearchClearButton.Content=NightwellIcons.Draw("close",16);
        HomeTasteButton.Content=NightwellIcons.Draw("more",24);
        HomeFavoritesButton.Content=HomeShortcutContent("heart","Избранное","Любимые треки");
        HomePlaylistsButton.Content=HomeShortcutContent("playlist","Плейлисты","Твои коллекции");
        HomeOfflineButton.Content=HomeShortcutContent("download","Офлайн","Без интернета");
        HomeDailyButton.Content=HomeShortcutContent("sparkle","Подборки дня","Новые открытия");
        CompactContinueButton.Content=NightwellIcons.Draw("continue",22);
        var handoff=new StackPanel{Orientation=Orientation.Horizontal};var handoffIcon=NightwellIcons.Draw("continue",20);handoffIcon.Margin=new Thickness(0,0,10,0);handoff.Children.Add(handoffIcon);handoff.Children.Add(new TextBlock{Text="Музыка на другом устройстве · Продолжить здесь",VerticalAlignment=VerticalAlignment.Center,TextTrimming=TextTrimming.CharacterEllipsis});RemoteContinueBanner.Content=handoff;
        CollectionActions.Content = NightwellIcons.Draw("more", 20);
        FullPrevious.Content = NightwellIcons.Draw("previous", 23);
        FullNext.Content = NightwellIcons.Draw("next", 23);
        MiniPrevious.Content = NightwellIcons.Draw("previous", 22);
        MiniNext.Content = NightwellIcons.Draw("next", 22);
        PlayerCloseButton.Content = NightwellIcons.Draw("down", 21);
        PlayerMoreButton.Content = NightwellIcons.Draw("more", 21);
        LyricsCloseButton.Content = NightwellIcons.Draw("close", 20);
        FullLyricsButton.Content = NightwellIcons.Draw("lyrics", 23);
        FullQueueButton.Content = NightwellIcons.Draw("queue", 23);
    }
}
