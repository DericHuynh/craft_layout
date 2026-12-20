#![allow(dead_code,elided_lifetimes_in_paths)]
mod views {
    pub trait Ret {type Value;}
    impl<'s,T> Ret for fn(&'s())->T {type Value=T;}
    type Scoped<F>=<F as Ret>::Value;
    pub trait Params {type Types;}
    #[derive(Clone,Copy,Debug)]
    pub struct Child<'s,T>(pub &'s T);
    impl<'s,T> Params for Child<'s,T>{type Types=(T,);}
    type Alias<'s,T>=Child<'s,T>;
    // Keep the equality witness inaccessible to downstream implementations.
    mod equality {
        pub trait Same<T>{fn as_same(&self)->&T;fn from_same(t:T)->Self;fn into_same(self)->T;}
        impl<T> Same<T> for T{fn as_same(&self)->&T{self}fn from_same(t:T)->Self{t}fn into_same(self)->T{self}}
    }
    use equality::Same;
    mod hidden{
        use super::{Scoped,Alias,Params,Same};
        pub trait Correct{}
        impl<'s,T:'s,F> Correct for F where F:Params<Types=(T,)>+Same<Scoped<fn(&'s())->Alias<T>>>{}
        #[derive(Clone,Copy,Debug)]
        pub struct Parent<F:Correct>(pub F);
        impl<'s,T:'s,F> Parent<F> where F:Params<Types=(T,)>+Same<Scoped<fn(&'s())->Alias<T>>>{
            pub fn new(x:&'s T)->Self{Self(F::from_same(super::Child(x)))}
            pub fn get(&self)->&'s T{self.0.as_same().0}
        }
    }
    // Re-export just the tuple constructor by using the glob in a forwarding module.
    mod export {pub use super::hidden::Parent;}
    #[doc(hidden)] pub use export::*;
    pub type Parent<'s,T>=hidden::Parent<Scoped<fn(&'s())->Alias<T>>>;
    pub trait Component<'s>{fn view(self)->&'s str;}
    impl<'s,T:'s+AsRef<str>,F> Component<'s> for hidden::Parent<F> where F:Params<Types=(T,)>+Same<Scoped<fn(&'s())->Alias<T>>> {
        fn view(self)->&'s str{self.0.into_same().0.as_ref()}
    }
}
use views::{Child,Parent,Component};
fn narrow<'a:'b,'b,T:'a>(p:Parent<'a,T>)->Parent<'b,T>{p}
fn main(){let p=Parent::new(&"hello");assert_eq!(*p.get(),"hello");let Parent(Child(s))=narrow(p);assert_eq!(*s,"hello");assert_eq!(Parent(Child(&"hey")).view(),"hey");}

#[cfg(invalid)]
fn bad_constructor() { let _ = Parent(123u32); }
