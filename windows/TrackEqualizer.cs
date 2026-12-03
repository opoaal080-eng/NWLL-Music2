using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using LibVLCSharp.Shared;

namespace Nightwell.Native;
public partial class MainWindow
{
    sealed record EqualizerSettings(bool Enabled,float Preamp,float[] Bands);
    sealed record EqualizerStore(EqualizerSettings Global,Dictionary<string,EqualizerSettings> Tracks);
    static EqualizerSettings FlatEqualizer()=>new(false,0,new float[10]);
    EqualizerStore eqStore=new(FlatEqualizer(),new());
    string EqPath=>Path.Combine(NativeAPI.Storage,"equalizer.json");
    string EqKey(string id)=>origin+"|"+account+"|"+id;
    void LoadEqualizer()
    {
        try{eqStore=JsonSerializer.Deserialize<EqualizerStore>(File.ReadAllText(EqPath))??eqStore;}catch{}
    }
    void SaveEqualizer()
    {
        try{Directory.CreateDirectory(NativeAPI.Storage);File.WriteAllText(EqPath+".tmp",JsonSerializer.Serialize(eqStore));File.Move(EqPath+".tmp",EqPath,true);}catch{}
    }
    EqualizerSettings EqualizerFor(string id)=>eqStore.Tracks.TryGetValue(EqKey(id),out var local)&&local.Enabled?local:eqStore.Global;
    static void ApplyEqualizer(LibVLCSharp.Shared.MediaPlayer target,EqualizerSettings settings)
    {
        if(!settings.Enabled){target.UnsetEqualizer();return;}
        using var equalizer=new Equalizer();
        equalizer.SetPreamp(Math.Clamp(settings.Preamp,-12f,12f));
        for(uint i=0;i<equalizer.BandCount&&i<settings.Bands.Length;i++)equalizer.SetAmp(Math.Clamp(settings.Bands[i],-12f,12f),i);
        if(!target.SetEqualizer(equalizer))throw new IOException("Не удалось применить эквалайзер");
    }
    void TrackSoundClick(object sender,RoutedEventArgs e){if(Current!=null)OpenEqualizer(Current.id);}
    void OpenEqualizer(string? id=null)
    {
        var config=id==null?eqStore.Global:eqStore.Tracks.GetValueOrDefault(EqKey(id),FlatEqualizer());
        var owner=account;var panel=new StackPanel();
        panel.Children.Add(Label(id==null?"Общий эквалайзер":"Звук трека"));
        var enabled=new CheckBox{Content=id==null?"Включить эквалайзер":"Индивидуальный эквалайзер",IsChecked=config.Enabled};panel.Children.Add(enabled);
        var preamp=new Slider{Minimum=-12,Maximum=12,Value=Math.Clamp(config.Preamp,-12,12),TickFrequency=1,IsSnapToTickEnabled=true};
        panel.Children.Add(Label("Предусиление"));panel.Children.Add(preamp);
        var bands=new List<Slider>();string[] frequencies={"60","170","310","600","1 к","3 к","6 к","12 к","14 к","16 к"};
        for(int i=0;i<10;i++){
            var row=new Grid{Margin=new Thickness(0,6,0,6)};
            row.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(65)});row.ColumnDefinitions.Add(new ColumnDefinition());
            row.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(58)});
            row.Children.Add(new TextBlock{Text=frequencies[i]+" Гц",VerticalAlignment=VerticalAlignment.Center});
            var slider=new Slider{Minimum=-12,Maximum=12,Value=i<config.Bands.Length?Math.Clamp(config.Bands[i],-12,12):0,TickFrequency=1,IsSnapToTickEnabled=true};
            Grid.SetColumn(slider,1);row.Children.Add(slider);bands.Add(slider);
            var value=new TextBlock{Text=slider.Value.ToString("+0;-0;0")+" дБ",VerticalAlignment=VerticalAlignment.Center,TextAlignment=TextAlignment.Right};
            slider.ValueChanged+=(_,_)=>value.Text=slider.Value.ToString("+0;-0;0")+" дБ";Grid.SetColumn(value,2);row.Children.Add(value);panel.Children.Add(row);
        }
        var preset=new ComboBox{ItemsSource=new[]{"Ровный","Бас","Вокал","Высокие частоты"},SelectedIndex=0};
        preset.SelectionChanged+=(_,_)=>{float[] values=preset.SelectedIndex switch{1=>new float[]{5,4,3,1,0,0,0,0,0,0},2=>new float[]{-2,-1,0,2,4,3,1,0,0,0},3=>new float[]{0,0,0,0,0,1,2,3,4,4},_=>new float[10]};for(int i=0;i<10;i++)bands[i].Value=values[i];};
        panel.Children.Add(Label("Пресеты"));panel.Children.Add(preset);
        var save=new Button{Content="Применить",Style=(Style)FindResource("PrimaryButton")};panel.Children.Add(save);
        var window=Sheet(id==null?"Эквалайзер":"Звук трека",panel,710);
        save.Click+=async(_,_)=>{
            if(owner!=account){window.Close();return;}
            var settings=new EqualizerSettings(enabled.IsChecked==true,(float)preamp.Value,bands.Select(x=>(float)x.Value).ToArray());
            if(id==null)eqStore=eqStore with{Global=settings};else eqStore.Tracks[EqKey(id)]=settings;
            SaveEqualizer();var active=EqualizerFor(currentID);if(player!=null)await AudioCommand(()=>ApplyEqualizer(player,active));window.Close();
        };
    }
}
