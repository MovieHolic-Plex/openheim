//! How a player's game reaches a server: a socket on a computer, a WebSocket in a browser.
use crate::{Info, ToClient, ToServer, link::Why};

pub(crate) enum Post { Open(Out), Got(ToClient), End(Why) }

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use crate::{FROM_SERVER, PROTOCOL, greet, greeting, pack, receive, with_port};
    use std::{io::{BufReader, Write}, net::{Shutdown, TcpStream, ToSocketAddrs}, sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel}, time::Duration};

    pub(crate) type Out = Sender<Vec<u8>>;
    fn lost(e: std::io::Error) -> Why { Why::Unreachable(e.to_string()) }

    pub(crate) fn dial(address: &str, hello: ToServer) -> Receiver<Post> {
        let (tell, post) = sync_channel(4000);
        let address = with_port(address);
        std::thread::spawn(move || { let why = talk(&address, &hello, &tell).err().unwrap_or(Why::Unreachable("closed".into())); let _ = tell.send(Post::End(why)); });
        post
    }
    fn open(address: &str) -> Result<TcpStream, Why> {
        let mut last = Why::Unreachable("no such address".into());
        for a in address.to_socket_addrs().map_err(lost)? {
            match TcpStream::connect_timeout(&a, Duration::from_secs(5)) {
                Ok(mut s) => {
                    s.set_nodelay(true).and_then(|()| s.set_read_timeout(Some(Duration::from_secs(8)))).and_then(|()| s.set_write_timeout(Some(Duration::from_secs(8)))).and_then(|()| greet(&mut s)).map_err(lost)?;
                    let theirs = greeting(&mut s).map_err(lost)?;
                    return if theirs == PROTOCOL { Ok(s) } else { Err(Why::Version(theirs)) };
                }
                Err(e) => last = lost(e),
            }
        }
        Err(last)
    }
    fn talk(address: &str, hello: &ToServer, tell: &SyncSender<Post>) -> Result<(), Why> {
        let mut socket = open(address)?;
        socket.write_all(&pack(hello)).map_err(lost)?;
        let (out, letters) = channel::<Vec<u8>>();
        let mut writer = socket.try_clone().map_err(lost)?;
        // Ends, and hangs up, when the link is dropped.
        std::thread::spawn(move || { for l in letters { if writer.write_all(&l).is_err() { break; } } let _ = writer.shutdown(Shutdown::Both); });
        if tell.send(Post::Open(out)).is_err() { return Ok(()); }
        let mut socket = BufReader::new(socket);
        while tell.send(Post::Got(receive(&mut socket, FROM_SERVER).map_err(lost)?)).is_ok() {}
        Ok(())
    }
    /// Ask a server how it is doing without joining.
    pub fn ask(address: &str) -> Result<Info, Why> {
        let mut s = open(&with_port(address))?;
        s.write_all(&pack(&ToServer::Ask)).map_err(lost)?;
        match receive(&mut s, 4096).map_err(lost)? { ToClient::Info(i) => Ok(i), _ => Err(Why::Unreachable("an odd answer".into())) }
    }
    /// The same, without waiting for the answer.
    pub fn ask_then(address: &str, then: impl FnOnce(Result<Info, Why>) + Send + 'static) { let address = address.to_owned(); std::thread::spawn(move || then(ask(&address))); }
}
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::*;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{ask, ask_then};

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use crate::{FROM_SERVER, PROTOCOL, greet, greeting, pack, receive};
    use std::{cell::RefCell, rc::Rc, sync::mpsc::{Receiver, channel}};
    use wasm_bindgen::{JsCast, prelude::Closure};
    use web_sys::{BinaryType, Event, MessageEvent, WebSocket};

    /// An open socket and what listens to it. Hangs up when dropped.
    pub(crate) struct Out { socket: WebSocket, _open: Closure<dyn FnMut(Event)>, _message: Closure<dyn FnMut(MessageEvent)>, _close: Closure<dyn FnMut(Event)> }
    impl Out { pub fn send(&self, bytes: Vec<u8>) -> Result<(), ()> { self.socket.send_with_u8_array(&bytes).map_err(|_| ()) } }
    impl Drop for Out {
        fn drop(&mut self) { self.socket.set_onopen(None); self.socket.set_onmessage(None); self.socket.set_onclose(None); let _ = self.socket.close(); }
    }

    /// A page served over https may only talk to servers with a certificate, except on this very machine.
    fn url(address: &str) -> String {
        let a = address.trim();
        if a.contains("://") { a.into() } else if a.starts_with("localhost") || a.starts_with("127.0.0.1") { format!("ws://{a}/ws") } else { format!("wss://{a}/ws") }
    }
    fn open(address: &str, hello: &ToServer, mut on: impl FnMut(Result<ToClient, Why>) + 'static) -> Result<Out, Why> {
        let socket = WebSocket::new(&url(address)).map_err(|_| Why::Unreachable("no such address".into()))?;
        socket.set_binary_type(BinaryType::Arraybuffer);
        let mut first = vec![];
        greet(&mut first).expect("fits in memory");
        first.extend(pack(hello));
        let on = Rc::new(RefCell::new(move |r| on(r)));
        let (s, also) = (socket.clone(), on.clone());
        let opened = Closure::<dyn FnMut(Event)>::new(move |_| { let _ = s.send_with_u8_array(&first); });
        let (mut greeted, mut bytes) = (false, Vec::<u8>::new());
        let message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let Ok(buffer) = e.data().dyn_into::<js_sys::ArrayBuffer>() else { return };
            bytes.extend(js_sys::Uint8Array::new(&buffer).to_vec());
            let mut from = &bytes[..];
            if !greeted {
                if from.len() < 8 { return; }
                match greeting(&mut from) { Ok(PROTOCOL) => greeted = true, Ok(n) => { on.borrow_mut()(Err(Why::Version(n))); return; } Err(e) => { on.borrow_mut()(Err(Why::Unreachable(e.to_string()))); return; } }
            }
            while let Some(n) = from.first_chunk::<4>().map(|n| u32::from_le_bytes(*n) as usize) {
                if n <= FROM_SERVER && from.len() < 4 + n { break; }
                match receive(&mut from, FROM_SERVER) { Ok(m) => on.borrow_mut()(Ok(m)), Err(e) => { on.borrow_mut()(Err(Why::Unreachable(e.to_string()))); return; } }
            }
            let used = bytes.len() - from.len();
            bytes.drain(..used);
        });
        let closed = Closure::<dyn FnMut(Event)>::new(move |_| also.borrow_mut()(Err(Why::Unreachable("closed".into()))));
        socket.set_onopen(Some(opened.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
        socket.set_onclose(Some(closed.as_ref().unchecked_ref()));
        Ok(Out { socket, _open: opened, _message: message, _close: closed })
    }
    pub(crate) fn dial(address: &str, hello: ToServer) -> Receiver<Post> {
        let (tell, post) = channel();
        let also = tell.clone();
        let _ = tell.send(match open(address, &hello, move |r| { let _ = also.send(match r { Ok(m) => Post::Got(m), Err(why) => Post::End(why) }); }) { Ok(out) => Post::Open(out), Err(why) => Post::End(why) });
        post
    }
    /// Ask a server how it is doing without joining.
    pub fn ask_then(address: &str, then: impl FnOnce(Result<Info, Why>) + 'static) {
        let line: Rc<RefCell<Option<Out>>> = Rc::default();
        let (mut then, held) = (Some(then), line.clone());
        let out = open(address, &ToServer::Ask, move |r| {
            if let Some(then) = then.take() { then(match r { Ok(ToClient::Info(i)) => Ok(i), Ok(_) => Err(Why::Unreachable("an odd answer".into())), Err(why) => Err(why) }); }
            // Hang up once this call is over.
            let held = held.clone();
            wasm_bindgen_futures::spawn_local(async move { held.borrow_mut().take(); });
        });
        if let Ok(out) = out { *line.borrow_mut() = Some(out); }
    }
}
#[cfg(target_arch = "wasm32")]
pub(crate) use browser::*;
#[cfg(target_arch = "wasm32")]
pub use browser::ask_then;
