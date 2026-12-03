using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace Nightwell.Native;

public partial class MainWindow
{
    ScrollViewer? iphoneLibrary;
    TextBlock? iphoneFavoriteCount;
    void CreateIPhoneLibrary()
    {
        if (Library.Children.OfType<Grid>().FirstOrDefault(g => Grid.GetRow(g) == 2) is not Grid area) return;
        var panel = new StackPanel { MaxWidth = 740, HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(4,8,4,20) };
        var favorites = new Grid { Height = 136 };
        var favoriteBackground = new Border { CornerRadius = new CornerRadius(24), Background = new LinearGradientBrush(
            Color.FromRgb(66,37,96), Color.FromRgb(29,23,48), 28) };
        favorites.Children.Add(favoriteBackground);
        var heart = NightwellIcons.Draw("heart", 62, Brushes.White, true);
        heart.HorizontalAlignment = HorizontalAlignment.Right; heart.VerticalAlignment = VerticalAlignment.Center;
        heart.Margin = new Thickness(0,0,32,0); favorites.Children.Add(heart);
        var title = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(24,0,110,0) };
        title.Children.Add(new TextBlock { Text="Избранное", FontSize=25, FontWeight=FontWeights.SemiBold, Foreground=Brushes.White });
        iphoneFavoriteCount = new TextBlock { Foreground=Brushes.White, Opacity=.65, Margin=new Thickness(0,6,0,0) };
        title.Children.Add(iphoneFavoriteCount); favorites.Children.Add(title);
        var favoriteButton = new Button { Style=(Style)FindResource("QuietButton"), Padding=new Thickness(0), Content=favorites,
            HorizontalContentAlignment=HorizontalAlignment.Stretch, Margin=new Thickness(0,0,0,14) };
        favoriteButton.Click += (_,_)=>Show("Избранное");
        // QuietButton's presenter centers content, so bind the tile to the available button width.
        favorites.SetBinding(WidthProperty,new System.Windows.Data.Binding("ActualWidth") { Source=favoriteButton });
        panel.Children.Add(favoriteButton);
        var tiles = new System.Windows.Controls.Primitives.UniformGrid { Columns=2 };
        void Tile(string label,string caption,string icon,Action action)
        {
            var row = new StackPanel { Orientation=Orientation.Horizontal, Margin=new Thickness(13,10,13,10) };
            var glyph = NightwellIcons.Draw(icon,28); glyph.Margin=new Thickness(0,0,15,0); row.Children.Add(glyph);
            var texts=new StackPanel();
            texts.Children.Add(new TextBlock { Text=label,FontSize=17,FontWeight=FontWeights.Medium });
            var detail=new TextBlock { Text=caption,FontSize=12,Margin=new Thickness(0,4,0,0) };
            detail.SetResourceReference(TextBlock.ForegroundProperty,"SecondaryBrush");texts.Children.Add(detail);
            row.Children.Add(texts);
            var button=new Button { Style=(Style)FindResource("QuietButton"), Content=row, MinHeight=82,Padding=new Thickness(0), Margin=new Thickness(0,4,8,4) };
            button.SetResourceReference(Control.BackgroundProperty,"SurfaceBrush");
            button.Click+=(_,_)=>action();tiles.Children.Add(button);
        }
        Tile("Плейлисты","Твои коллекции","playlist",()=>Show("Плейлисты"));
        Tile("Офлайн","Скачанная музыка","download",()=>Show("Офлайн"));
        Tile("Подборки дня","Новые открытия","sparkle",()=>_ = Guard(()=>BrowsePlaylists(true)));
        Tile("Перенос музыки","Из других сервисов","upload",NativeTransfer);
        Tile("История","Недавние прослушивания","history",OpenHistory);
        Tile("Music Identity","Твоя музыкальная статистика","identity",OpenMusicIdentity);
        panel.Children.Add(tiles);
        iphoneLibrary = new ScrollViewer { Content=panel, VerticalScrollBarVisibility=ScrollBarVisibility.Auto, Visibility=Visibility.Collapsed };
        Panel.SetZIndex(iphoneLibrary,6);area.Children.Add(iphoneLibrary);
    }
    void UpdateIPhoneLibrary(string destination)
    {
        if(iphoneLibrary==null)return;
        bool overview=destination=="Медиатека";
        iphoneLibrary.Visibility=overview?Visibility.Visible:Visibility.Collapsed;
        Tracks.Visibility=overview?Visibility.Collapsed:Visibility.Visible;
        if(EmptyStateTitle.Parent is StackPanel empty) {
            if(overview) empty.Visibility=Visibility.Collapsed;
            else empty.ClearValue(VisibilityProperty);
        }
        if(!overview)return;
        CollectionActions.Visibility=Visibility.Collapsed;LibraryCount.Visibility=Visibility.Collapsed;
        // The empty state belongs to track lists, never to the collection overview.
        if(iphoneFavoriteCount!=null)iphoneFavoriteCount.Text=$"Треков: {likes.Count}";
    }
}
