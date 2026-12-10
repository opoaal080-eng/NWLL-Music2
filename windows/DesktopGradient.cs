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
        if(desktopGradient==null)desktopGradient=new LinearGradientBrush{
            StartPoint=new Point(.12,0),EndPoint=new Point(.88,1),
            GradientStops=new GradientStopCollection{new GradientStop(Color.FromRgb(25,35,52),0),new GradientStop(Color.FromRgb(18,23,34),.48),new GradientStop(Color.FromRgb(9,12,17),1)}};
        return desktopGradient;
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
        Ribbon.SetPalette(desktopAccent,desktopAccent2);Ribbon.Opacity=.32;
        var gradient=(LinearGradientBrush)DesktopGradient();
        var dark=Color.FromRgb(10,13,20);
        var colors=new[]{BlendDesktop(dark,desktopAccent,.38),BlendDesktop(dark,desktopAccent2,.17),Color.FromRgb(8,10,15)};
        for(int i=0;i<colors.Length;i++)gradient.GradientStops[i].BeginAnimation(GradientStop.ColorProperty,new ColorAnimation(colors[i],TimeSpan.FromMilliseconds(650)){EasingFunction=new QuadraticEase{EasingMode=EasingMode.EaseInOut}});
    }
    async System.Threading.Tasks.Task RefreshDesktopRecent(){if(IsDesignPreview||DesktopRecentTracks==null)return;string owner=account;var history=await GetIdentity();if(account!=owner||!Home.IsVisible||backgroundOnly)return;var tracks=history.OrderByDescending(v=>v.Started).Select(v=>v.Track).DistinctBy(v=>v.id).Take(6).ToList();DesktopRecentTracks.Children.Clear();DesktopRecentSection.Visibility=tracks.Count>0?Visibility.Visible:Visibility.Collapsed;foreach(var track in tracks){var row=new StackPanel{Width=188};var artwork=new NativeArtworkView{Width=152,Height=152,Stretch=Stretch.UniformToFill,DataContext=track,HorizontalAlignment=HorizontalAlignment.Left,Clip=new RectangleGeometry(new Rect(0,0,152,152),12,12)};row.Children.Add(artwork);row.Children.Add(new TextBlock{Text=track.title,FontSize=15,FontWeight=FontWeights.SemiBold,Margin=new Thickness(0,9,0,0),TextTrimming=TextTrimming.CharacterEllipsis});row.Children.Add(new TextBlock{Text=track.artist,FontSize=12,Foreground=SecondaryText,Margin=new Thickness(0,4,0,0),TextTrimming=TextTrimming.CharacterEllipsis});var button=new Button{Content=row,Style=(Style)FindResource("QuietButton"),Padding=new Thickness(8),HorizontalContentAlignment=HorizontalAlignment.Left,Margin=new Thickness(0,0,8,8),ToolTip=track.title};button.Click+=(_,_)=>{if(roomCode.Length>0){_=Guard(()=>RoomCommand("track",track.id));return;}ClearSmartRepeat();ResetOfflineRhythm();holidayWaveActive=false;queue=new(){track};index=0;wave=false;TakePlaybackHere();PlayCurrent();};var card=new Grid{Width=188,Margin=new Thickness(0,0,8,8)};button.Margin=new Thickness(0);card.Children.Add(button);var more=new Button{Content=NightwellIcons.Draw("more",18),Style=(Style)FindResource("IconButton"),Width=32,Height=32,HorizontalAlignment=HorizontalAlignment.Right,VerticalAlignment=VerticalAlignment.Top,Margin=new Thickness(0,12,12,0),Background=new SolidColorBrush(Color.FromArgb(180,12,14,18)),ToolTip="Действия с треком"};more.Click+=(_,_)=>TrackMenu(track,more);card.Children.Add(more);DesktopRecentTracks.Children.Add(card);}}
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
