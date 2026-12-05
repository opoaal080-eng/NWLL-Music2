package fun.nightwell.music;
import org.junit.Test;
import static org.junit.Assert.*;
import java.util.concurrent.atomic.AtomicInteger;
public class NetworkRetryTest {
 @Test public void retriesTemporaryGet() throws Exception {AtomicInteger count=new AtomicInteger();String result=NetworkRetry.run(true,()->false,()->{if(count.incrementAndGet()<3)throw new NetworkRetry.HttpFailure(503,"temporary");return "ok";},ms->{});assertEquals("ok",result);assertEquals(3,count.get());}
 @Test public void neverRetriesMutation() throws Exception {AtomicInteger count=new AtomicInteger();try{NetworkRetry.run(false,()->false,()->{count.incrementAndGet();throw new NetworkRetry.HttpFailure(503,"temporary");},ms->{});fail();}catch(NetworkRetry.HttpFailure expected){assertEquals(1,count.get());}}
 @Test public void honorsCancellation() throws Exception {AtomicInteger count=new AtomicInteger();try{NetworkRetry.run(true,()->true,()->{count.incrementAndGet();return "ok";},ms->{});fail();}catch(java.io.InterruptedIOException expected){assertEquals(0,count.get());}}
}
