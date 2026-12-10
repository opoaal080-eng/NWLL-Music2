using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace Nightwell.Native;

public partial class MainWindow
{
    // Keep theme selection local to this Windows device, separate from server
    // account settings and the debounced playback settings file.
    string visualTheme = "standard";
    readonly List<ComboBox> visualThemeSelectors = new();
    string ThemeSettingsPath => Path.Combine(NativeAPI.Storage, "windows-appearance.json");

    void InitializeVisualTheme()
    {
        string preferred = "standard";
        try
        {
            using var json = JsonDocument.Parse(File.ReadAllText(ThemeSettingsPath));
            if (json.RootElement.TryGetProperty("theme", out var value))
                preferred = value.GetString() switch { "vice" => "vice", "winter" => "winter", _ => "standard" };
        }
        catch { /* First run uses the same standard theme as iOS. */ }
        ApplyVisualTheme(preferred, false);
    }

    ComboBox CreateVisualThemeSelector()
    {
        var picker = new ComboBox { MinWidth = 218, HorizontalAlignment = HorizontalAlignment.Stretch,
                                    ToolTip = "Переключить оформление всех разделов Nightwell Music" };
        picker.Items.Add("Стандартная · чёрно-белая");
        picker.Items.Add("Vice Nights · закат");
        picker.Items.Add("Winter Edition · зимняя ночь");
        picker.SelectedIndex = visualTheme == "winter" ? 2 : visualTheme == "vice" ? 1 : 0;
        picker.SelectionChanged += (_, _) =>
        {
            if (picker.SelectedIndex < 0) return;
            ApplyVisualTheme(picker.SelectedIndex == 2 ? "winter" : picker.SelectedIndex == 1 ? "vice" : "standard");
        };
        visualThemeSelectors.Add(picker);
        return picker;
    }

    void SetThemeToken(string key, string hex)
    {
        var color = (Color)ColorConverter.ConvertFromString(hex);
        // Prefer changing the shared brush, which updates already-created panels,
        // styles and popups without rebuilding their content or losing state.
        if (Application.Current.Resources[key] is SolidColorBrush brush && !brush.IsFrozen)
            brush.Color = color;
        else
            Application.Current.Resources[key] = new SolidColorBrush(color);
    }

    void ApplyVisualTheme(string requested, bool save = true)
    {
        bool vice = requested == "vice";
        bool winter = requested == "winter";
        visualTheme = winter ? "winter" : vice ? "vice" : "standard";
        var palette = new Dictionary<string, (string basic, string vice)>
        {
            ["WindowBrush"] = ("#101216", "#15101C"),
            ["SurfaceBrush"] = ("#1A1D23", "#201828"),
            ["CollectionSurfaceBrush"] = ("#E51A1D23", "#E5261C30"),
            ["FavoritesSurfaceBrush"] = ("#2B3039", "#523359"),
            ["RaisedBrush"] = ("#242933", "#32263E"),
            ["InputBrush"] = ("#20242C", "#2C2236"),
            ["HoverBrush"] = ("#303640", "#493651"),
            ["LineBrush"] = ("#30353F", "#654E70"),
            ["TextBrush"] = ("#F5F6F8", "#FFF8FC"),
            ["SecondaryBrush"] = ("#BEC4CE", "#DAC8DE"),
            ["MutedBrush"] = ("#929AA8", "#B4A0BD"),
            ["AccentBrush"] = ("#E4E9F1", "#FFBDD2"),
            ["AccentSurfaceBrush"] = ("#343C49", "#533C60"),
            ["SelectionBrush"] = ("#303846", "#62436B"),
            ["RailBrush"] = ("#15181D", "#231A2B"),
            ["PaneBrush"] = ("#1B1F26", "#2A2132"),
            ["SidebarSelectionBrush"] = ("#303743", "#654571"),
            ["SideSecondaryBrush"] = ("#B8C0CC", "#CAB6D0"),
            ["DockBrush"] = ("#FF1B1F26", "#C92D2137"),
            ["PrimaryButtonBrush"] = ("#EB353E4D", "#E94A3159"),
            ["PrimaryHoverBrush"] = ("#EE475363", "#ED644375"),
            ["PrimaryPressedBrush"] = ("#F05A687A", "#F0785582"),
            ["QuietHoverBrush"] = ("#403C3C40", "#4F71516F"),
            ["QuietPressedBrush"] = ("#65545459", "#6D815B7D"),
            ["PlayerButtonBrush"] = ("#DF28282C", "#D53A2D42"),
            ["PlayerHoverBrush"] = ("#F13F3F44", "#EC63445D"),
            ["PlayerPressedBrush"] = ("#EF56565D", "#EF75556B"),
            ["PlayerOutlineBrush"] = ("#426D7889", "#D5F4C7DE"),
            ["PlayerHoverOutlineBrush"] = ("#F3E5E5E8", "#FFFFE1F2"),
            ["PlayerActionBrush"] = ("#D627272A", "#C9433046"),
            ["PlayerActionHoverBrush"] = ("#EF444449", "#E95D425B"),
            ["PlayerActionPressedBrush"] = ("#EA5A5A60", "#ED75516D"),
            ["PlayerActionOutlineBrush"] = ("#426D7889", "#BDECC1D8"),
            ["PlayerActiveBrush"] = ("#E24A4A4F", "#E76A4063"),
            ["SliderActiveBrush"] = ("#DEDEE2", "#FBC6DB"),
            ["SliderInactiveBrush"] = ("#46505D", "#725A77"),
            ["SliderThumbBrush"] = ("#F4F4F6", "#FFE7F3")
        };
        foreach (var item in palette)
            SetThemeToken(item.Key, vice ? item.Value.vice : item.Value.basic);
        if(winter) {
            var winterPalette = new Dictionary<string,string> {
                ["WindowBrush"]="#101822",["SurfaceBrush"]="#182332",["CollectionSurfaceBrush"]="#E51B2838",["FavoritesSurfaceBrush"]="#324252",["RaisedBrush"]="#233244",["InputBrush"]="#1D2938",
                ["RailBrush"]="#16212D",["PaneBrush"]="#1C2836",["HoverBrush"]="#304256",["LineBrush"]="#41556B",
                ["TextBrush"]="#F8F3E9",["SecondaryBrush"]="#C8D1DD",["MutedBrush"]="#98AABC",["AccentBrush"]="#E6C996",
                ["AccentSurfaceBrush"]="#394759",["SelectionBrush"]="#33465A",["SidebarSelectionBrush"]="#34475B",["SideSecondaryBrush"]="#BECBD8",
                ["DockBrush"]="#C9192632",["PrimaryButtonBrush"]="#E63B4B5B",["PrimaryHoverBrush"]="#F14E6173",["PrimaryPressedBrush"]="#F0647787",
                ["QuietHoverBrush"]="#40576A7F",["QuietPressedBrush"]="#65576A7F",["SliderActiveBrush"]="#E6C996",["SliderInactiveBrush"]="#43566B",["SliderThumbBrush"]="#FFF4DC"
            };
            foreach(var item in winterPalette) SetThemeToken(item.Key,item.Value);
        }

        // Vice Nights owns the home/library background; artwork-based ambient
        // still owns the full-screen player in BOTH themes.
        SnowScene.Visibility = winter ? Visibility.Visible : Visibility.Collapsed;
        ViceSunsetBackdrop.Visibility = vice ? Visibility.Visible : Visibility.Collapsed;
        ViceScrim.Visibility = vice ? Visibility.Visible : Visibility.Collapsed;
        VicePalmFoliage.Visibility = vice && PlayerPage.Visibility != Visibility.Visible
            ? Visibility.Visible : Visibility.Collapsed;
        if (desktopShell != null) desktopShell.Background = (Brush)FindResource("WindowBrush");
        if (desktopSidebar != null) desktopSidebar.Background = (Brush)FindResource("RailBrush");
        if (queuePane != null) queuePane.Background = (Brush)FindResource("RailBrush");
        if (settingsPane != null) settingsPane.Background = (Brush)FindResource("PaneBrush");
        if (profilePane != null) profilePane.Background = (Brush)FindResource("PaneBrush");
        if (familyPane != null) familyPane.Background = (Brush)FindResource("PaneBrush");
        Dock.Background = Brushes.Transparent;
        MiniProgress.Background = (Brush)FindResource("AccentBrush");

        // Ensure toggles refresh with the new palette even when their state
        // has not changed since the previous theme.
        ShuffleButton.Tag = null;
        RepeatButton.Tag = null;
        SetMode(ShuffleButton, shuffle);
        SetMode(RepeatButton, repeat > 0);
        UpdateSidebarSelection();
        foreach (var picker in visualThemeSelectors.ToArray())
        {
            if (!picker.IsLoaded && picker.Parent == null) { visualThemeSelectors.Remove(picker); continue; }
            int index = winter ? 2 : vice ? 1 : 0;
            if (picker.SelectedIndex != index) picker.SelectedIndex = index;
        }
        if (!save) return;
        try
        {
            Directory.CreateDirectory(NativeAPI.Storage);
            string file = ThemeSettingsPath;
            string temp = file + ".tmp";
            File.WriteAllText(temp, JsonSerializer.Serialize(new { theme = visualTheme }));
            File.Move(temp, file, true);
        }
        catch { /* Appearance still changes without filesystem access. */ }
    }
}
