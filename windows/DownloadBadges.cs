using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Data;

namespace Nightwell.Native;
public partial class MainWindow
{
    readonly HashSet<string> downloadedIds=new();
    public static readonly DependencyProperty DownloadRevisionProperty=DependencyProperty.Register(nameof(DownloadRevision),typeof(int),typeof(MainWindow),new PropertyMetadata(0));
    public int DownloadRevision{get=>(int)GetValue(DownloadRevisionProperty);set=>SetValue(DownloadRevisionProperty,value);}
    internal bool IsDownloaded(string id)=>downloadedIds.Contains(id);
    async Task RefreshDownloadBadges()
    {
        try{var items=await Task.Run(ReadOffline);downloadedIds.Clear();foreach(var track in items)downloadedIds.Add(track.id);DownloadRevision++;}
        catch{}
    }
    void MarkDownloaded(string id,bool value){if(value?downloadedIds.Add(id):downloadedIds.Remove(id))DownloadRevision++;}
}
public sealed class DownloadBadgeConverter:IMultiValueConverter
{
    public object Convert(object[] values,Type targetType,object parameter,CultureInfo culture)
        =>values.Length>0&&values[0] is string id&&Application.Current.MainWindow is MainWindow window&&window.IsDownloaded(id)?Visibility.Visible:Visibility.Collapsed;
    public object[] ConvertBack(object value,Type[] targetTypes,object parameter,CultureInfo culture)=>throw new NotSupportedException();
}
