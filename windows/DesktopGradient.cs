using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;

namespace Nightwell.Native;
public partial class MainWindow
{
    Color desktopAccent=Color.FromRgb(90,120,165);
    Color desktopAccent2=Color.FromRgb(75,85,130);
    LinearGradientBrush? desktopGradient;
    Brush DesktopGradient()
    {
        if(visualTheme=="terminal")return (Brush)FindResource("WindowBrush");
        if(desktopGradient==null)desktopGradient=new LinearGradientBrush{
            StartPoint=new Point(.08,0),EndPoint=new Point(.92,1),ColorInterpolationMode=ColorInterpolationMode.ScRgbLinearInterpolation,
            GradientStops=new GradientStopCollection{new GradientStop(Color.FromRgb(25,35,52),0),new GradientStop(Color.FromRgb(23,31,45),.23),new GradientStop(Color.FromRgb(18,23,34),.50),new GradientStop(Color.FromRgb(12,16,24),.78),new GradientStop(Color.FromRgb(9,12,17),1)}};
        return desktopGradient;
    }
    UIElement GradientDither(){
        const int size=128;var random=new Random(6248);var pixels=new byte[size*size*4];
        for(int p=0;p<pixels.Length;p+=4){byte a=(byte)random.Next(0,4);byte v=random.Next(2)==0?(byte)0:(byte)255;pixels[p]=pixels[p+1]=pixels[p+2]=v;pixels[p+3]=a;}
        var image=BitmapSource.Create(size,size,96,96,PixelFormats.Bgra32,null,pixels,size*4);image.Freeze();
        var brush=new ImageBrush(image){TileMode=TileMode.Tile,ViewportUnits=BrushMappingMode.Absolute,Viewport=new Rect(0,0,size,size),Stretch=Stretch.Fill};brush.Freeze();
        var layer=new Border{Background=brush,IsHitTestVisible=false};RenderOptions.SetBitmapScalingMode(layer,BitmapScalingMode.NearestNeighbor);return layer;
    }
    static Color BlendDesktop(Color a,Color b,double factor)
    {
        byte Mix(byte x,byte y)=>(byte)Math.Clamp(Math.Round(x+(y-x)*factor),0,255);
        return Color.FromRgb(Mix(a.R,b.R),Mix(a.G,b.G),Mix(a.B,b.B));
    }
    void SetDesktopArtworkGradient(BitmapSource? source)
    {
        desktopAccent=Color.FromRgb(90,120,165);desktopAccent2=Color.FromRgb(75,85,130);
        if(source!=null)try{
            var scaled=new TransformedBitmap(source,new ScaleTransform(32d/source.PixelWidth,32d/source.PixelHeight));
            var converted=new FormatConvertedBitmap(scaled,PixelFormats.Bgra32,null,0);
            byte[] data=new byte[32*32*4];converted.CopyPixels(data,128,0);
            double[] weights=new double[12],red=new double[12],green=new double[12],blue=new double[12];
            for(int i=0;i<data.Length;i+=4){
                if(data[i+3]<128)continue;
                double b=data[i]/255d,g=data[i+1]/255d,r=data[i+2]/255d;
                double hi=Math.Max(r,Math.Max(g,b)),lo=Math.Min(r,Math.Min(g,b)),chroma=hi-lo;
                if(chroma<.10||hi<.10)continue;
                double hue=hi==r?(g-b)/chroma:hi==g?2+(b-r)/chroma:4+(r-g)/chroma;
                int bucket=(int)Math.Floor((hue+6)%6*2)%12;
                double weight=chroma*chroma*(.4+hi);weights[bucket]+=weight;red[bucket]+=r*weight;green[bucket]+=g*weight;blue[bucket]+=b*weight;
            }
            int first=0,second=-1;for(int i=1;i<12;i++)if(weights[i]>weights[first])first=i;
            for(int i=0;i<12;i++)if(i!=first&&Math.Min(Math.Abs(i-first),12-Math.Abs(i-first))>=2&&(second<0||weights[i]>weights[second]))second=i;
            Color Pick(int k)=>Color.FromRgb((byte)(red[k]/weights[k]*255),(byte)(green[k]/weights[k]*255),(byte)(blue[k]/weights[k]*255));
            if(weights[first]>.25){desktopAccent=Pick(first);desktopAccent2=second>=0&&weights[second]>.25?Pick(second):desktopAccent;}
        }catch{}
        Ribbon.SetPalette(desktopAccent,desktopAccent2);Ribbon.Opacity=visualTheme=="terminal"?0:.22;
        if(visualTheme=="terminal")return;
        var gradient=(LinearGradientBrush)DesktopGradient();
        var dark=Color.FromRgb(10,13,20);
        var top=BlendDesktop(dark,desktopAccent,.38);var middle=BlendDesktop(dark,desktopAccent2,.17);var bottom=Color.FromRgb(8,10,15);
        var colors=new[]{top,BlendDesktop(top,middle,.35),middle,BlendDesktop(middle,bottom,.65),bottom};
        for(int i=0;i<colors.Length;i++)gradient.GradientStops[i].BeginAnimation(GradientStop.ColorProperty,new ColorAnimation(colors[i],TimeSpan.FromMilliseconds(650)){EasingFunction=new QuadraticEase{EasingMode=EasingMode.EaseInOut}});
    }
    readonly System.Collections.Generic.List<Track> sessionRecent=new();
    string recentOwner="";
    readonly System.Collections.Generic.List<Track> recentDisk=new();
    string renderedRecentSignature="";
    void UpdateRecentOnTrackChange(){if(IsDesignPreview||Current==null)return;EnsureRecentOwner();var current=Current;sessionRecent.RemoveAll(t=>t.id==current.id);sessionRecent.Insert(0,current);if(sessionRecent.Count>6)sessionRecent.RemoveRange(6,sessionRecent.Count-6);RenderDesktopRecent(sessionRecent.Concat(recentDisk).DistinctBy(t=>t.id).Take(6));_=RefreshDesktopRecent();}
    void EnsureRecentOwner(){if(recentOwner!=account){recentOwner=account;sessionRecent.Clear();recentDisk.Clear();renderedRecentSignature="";DesktopRecentTracks.Children.Clear();DesktopRecentSection.Visibility=Visibility.Collapsed;}}
    async System.Threading.Tasks.Task RefreshDesktopRecent()
    {
        if(IsDesignPreview||DesktopRecentTracks==null)return;
        EnsureRecentOwner();string owner=account;var history=await GetIdentity();
        if(account!=owner||backgroundOnly)return;
        recentDisk.Clear();recentDisk.AddRange(history.OrderByDescending(v=>v.Started).Select(v=>v.Track).DistinctBy(t=>t.id).Take(6));
        var tracks=sessionRecent.Concat(recentDisk).DistinctBy(v=>v.id).Take(6).ToList();
        RenderDesktopRecent(tracks);
    }
    void RenderDesktopRecent(System.Collections.Generic.IEnumerable<Track> tracks)
    {
        var entries=tracks.Take(6).ToList();string signature=string.Join("|",entries.Select(t=>t.id));if(!IsDesignPreview&&signature==renderedRecentSignature)return;renderedRecentSignature=signature;
        DesktopRecentTracks.Children.Clear();
        foreach(var track in entries)
        {
            var card=new StackPanel{Width=160,Margin=new Thickness(0,0,16,16)};
            // A square artwork host is the sole anchor for the ellipsis.
            var coverHost=new Grid{Width=160,Height=160,ClipToBounds=true};
            var cover=IsDesignPreview?new Image{Source=PreviewCover(),Stretch=Stretch.UniformToFill}:new NativeArtworkView{DataContext=track,Stretch=Stretch.UniformToFill};
            var coverClip=new Border{CornerRadius=new CornerRadius(12),Child=cover};
            coverHost.Children.Add(coverClip);
            coverHost.SizeChanged+=(_,_)=>coverClip.Clip=new RectangleGeometry(new Rect(0,0,coverHost.ActualWidth,coverHost.ActualHeight),12,12);
            var play=new Button{Style=(Style)FindResource("QuietButton"),Padding=new Thickness(0),Margin=new Thickness(0),Background=Brushes.Transparent,BorderThickness=new Thickness(0),HorizontalAlignment=HorizontalAlignment.Stretch,VerticalAlignment=VerticalAlignment.Stretch,ToolTip=track.title,Content=new Border{Background=Brushes.Transparent}};
            System.Windows.Automation.AutomationProperties.SetName(play,"Воспроизвести "+track.title);
            play.Click+=(_,_)=>{if(roomCode.Length>0){_=Guard(()=>RoomCommand("track",track.id));return;}ClearSmartRepeat();ResetOfflineRhythm();holidayWaveActive=false;queue=new(){track};index=0;wave=false;TakePlaybackHere();PlayCurrent();};
            coverHost.Children.Add(play);
            var glyph=NightwellIcons.Draw("more",20,Brushes.White);
            glyph.Effect=new System.Windows.Media.Effects.DropShadowEffect{Color=Colors.Black,BlurRadius=5,ShadowDepth=0,Opacity=.95};
            var more=new Button{Content=glyph,Style=(Style)FindResource("IconButton"),Width=32,Height=32,HorizontalAlignment=HorizontalAlignment.Right,VerticalAlignment=VerticalAlignment.Top,Margin=new Thickness(0,6,6,0),Background=Brushes.Transparent,BorderThickness=new Thickness(0),ToolTip="Действия с треком"};
            System.Windows.Automation.AutomationProperties.SetName(more,"Действия: "+track.title);
            more.Click+=(_,_)=>TrackMenu(track,more);coverHost.Children.Add(more);
            coverHost.Children.Add(new DesktopPlayingIndicator{TrackId=track.id,Width=28,Height=24,HorizontalAlignment=HorizontalAlignment.Left,VerticalAlignment=VerticalAlignment.Bottom,Margin=new Thickness(10),IsHitTestVisible=false});
            card.Children.Add(coverHost);
            card.Children.Add(new TextBlock{Text=track.title,FontSize=15,FontWeight=FontWeights.SemiBold,Margin=new Thickness(0,8,0,0),TextTrimming=TextTrimming.CharacterEllipsis,ToolTip=track.title});
            card.Children.Add(new TextBlock{Text=track.artist,FontSize=12,Foreground=SecondaryText,Margin=new Thickness(0,4,0,0),TextTrimming=TextTrimming.CharacterEllipsis,ToolTip=track.artist});
            DesktopRecentTracks.Children.Add(card);
        }
        DesktopRecentSection.Visibility=DesktopRecentTracks.Children.Count>0?Visibility.Visible:Visibility.Collapsed;
        ResizeDesktopRecentCards();
    }
    void ResizeDesktopRecentCards()
    {
        double available=DesktopRecentTracks.ActualWidth;
        if(available<100)return;
        int columns=Math.Clamp((int)Math.Floor((available+16)/170),2,6);
        double size=Math.Floor((available-columns*16)/columns);
        foreach(var card in DesktopRecentTracks.Children.OfType<StackPanel>())
        {
            card.Width=size;
            if(card.Children[0] is Grid cover){cover.Width=size;cover.Height=size;}
        }
    }
    Grid HomeShortcutContent(string icon,string title,string description)
    {
        var row=new Grid{VerticalAlignment=VerticalAlignment.Center};
        row.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(40)});
        row.ColumnDefinitions.Add(new ColumnDefinition());
        var glyph=NightwellIcons.Draw(icon,24);glyph.HorizontalAlignment=HorizontalAlignment.Left;glyph.VerticalAlignment=VerticalAlignment.Center;row.Children.Add(glyph);
        var labels=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
        labels.Children.Add(new TextBlock{Text=title,FontSize=15,FontWeight=FontWeights.SemiBold,TextTrimming=TextTrimming.CharacterEllipsis});
        labels.Children.Add(new TextBlock{Text=description,FontSize=12,Foreground=SecondaryText,TextTrimming=TextTrimming.CharacterEllipsis,Margin=new Thickness(0,4,0,0)});
        Grid.SetColumn(labels,1);row.Children.Add(labels);return row;
    }
    StackPanel ProfileActionContent(string icon,string title,string description)
    {
        var row=new StackPanel{Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center};
        var glyph=NightwellIcons.Draw(icon,26);glyph.Margin=new Thickness(0,0,16,0);row.Children.Add(glyph);
        var details=new StackPanel();
        details.Children.Add(new TextBlock{Text=title,FontSize=17,FontWeight=FontWeights.SemiBold});
        details.Children.Add(new TextBlock{Text=description,FontSize=12,Foreground=SecondaryText,Margin=new Thickness(0,5,0,0)});
        row.Children.Add(details);return row;
    }
    Button ProfileAction(string icon,string title,string description,Action run)
    {
        var button=new Button{Content=ProfileActionContent(icon,title,description),Style=(Style)FindResource("QuietButton"),HorizontalContentAlignment=HorizontalAlignment.Left,Padding=new Thickness(12,8,12,8),Height=72,Margin=new Thickness(0,3,8,3),ToolTip=title};
        button.Click+=(_,_)=>run();return button;
    }
}
