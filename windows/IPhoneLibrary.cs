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
        var panel = new StackPanel { MaxWidth = 1400, HorizontalAlignment = HorizontalAlignment.Stretch, Margin = new Thickness(0,0,0,12) };
        var favorites = new Grid { Height = 104 };
        var favoriteBackground = new Border { CornerRadius = new CornerRadius(12) };favoriteBackground.SetResourceReference(Border.BackgroundProperty,"FavoritesSurfaceBrush");
        favorites.Children.Add(favoriteBackground);
        var heart = NightwellIcons.Draw("heart", 48, Brushes.White, true);
        heart.HorizontalAlignment = HorizontalAlignment.Right; heart.VerticalAlignment = VerticalAlignment.Center;
        heart.Margin = new Thickness(0,0,24,0); favorites.Children.Add(heart);
        var title = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(20,0,110,0) };
        title.Children.Add(new TextBlock { Text="Избранное", FontSize=25, FontWeight=FontWeights.SemiBold, Foreground=Brushes.White });
        iphoneFavoriteCount = new TextBlock { Foreground=Brushes.White, Opacity=.65, Margin=new Thickness(0,6,0,0) };
        title.Children.Add(iphoneFavoriteCount); favorites.Children.Add(title);
        var favoriteButton = new Button { Style=(Style)FindResource("LibraryTileButton"), Background=Brushes.Transparent, Padding=new Thickness(0), Content=favorites,
            HorizontalContentAlignment=HorizontalAlignment.Stretch, Margin=new Thickness(0,0,0,12) };
        favoriteButton.Click += (_,_)=>Show("Избранное");
        // QuietButton's presenter centers content, so bind the tile to the available button width.

        panel.Children.Add(favoriteButton);
        var tiles = new System.Windows.Controls.Primitives.UniformGrid { Columns=2, Margin=new Thickness(-4,0,-4,0) };
        panel.SizeChanged+=(_,_)=>{tiles.Columns=panel.ActualWidth>=660?3:2;favorites.Height=panel.ActualWidth<850?92:112;};
        void Tile(string label,string caption,string icon,Action action)
        {
            var row = new Grid { Margin=new Thickness(12,8,12,8) };
            row.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(44)});row.ColumnDefinitions.Add(new ColumnDefinition());
            var glyph = NightwellIcons.Draw(icon,22);glyph.HorizontalAlignment=HorizontalAlignment.Center;glyph.VerticalAlignment=VerticalAlignment.Center; var iconBox=new Border{Width=36,Height=36,CornerRadius=new CornerRadius(9),Child=glyph,HorizontalAlignment=HorizontalAlignment.Left,VerticalAlignment=VerticalAlignment.Center};iconBox.SetResourceReference(Border.BackgroundProperty,"AccentSurfaceBrush");row.Children.Add(iconBox);
            var texts=new StackPanel{VerticalAlignment=VerticalAlignment.Center};Grid.SetColumn(texts,1);
            texts.Children.Add(new TextBlock { Text=label,FontSize=15,FontWeight=FontWeights.Medium,TextTrimming=TextTrimming.CharacterEllipsis });
            var detail=new TextBlock { Text=caption,FontSize=12,Margin=new Thickness(0,4,0,0),TextTrimming=TextTrimming.CharacterEllipsis };
            detail.SetResourceReference(TextBlock.ForegroundProperty,"SecondaryBrush");texts.Children.Add(detail);
            row.Children.Add(texts);
            var button=new Button { Style=(Style)FindResource("LibraryTileButton"), Content=row, MinHeight=72,Padding=new Thickness(0),HorizontalContentAlignment=HorizontalAlignment.Stretch, Margin=new Thickness(4) };
            button.SetResourceReference(Control.BackgroundProperty,"CollectionSurfaceBrush");
            button.Click+=(_,_)=>action();tiles.Children.Add(button);
        }
        Tile("Плейлисты","Твои коллекции","playlist",()=>Show("Плейлисты"));
        Tile("Исполнители","Избранные артисты","profile",()=>_ = Guard(OpenDesktopArtists));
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
