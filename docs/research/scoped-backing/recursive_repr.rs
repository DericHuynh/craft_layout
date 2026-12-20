#![allow(dead_code,elided_lifetimes_in_paths)]
trait Ret{type Value;}
impl<'a,T> Ret for fn(&'a())->T{type Value=T;}
type Scoped<F>=<F as Ret>::Value;
#[derive(Clone,Debug)] struct Child<'a>(&'a str);
mod hidden {
    #[derive(Clone,Debug)]
    pub struct Tree<C>{pub child:C,pub children:Vec<Self>}
}
type Tree<'s>=hidden::Tree<Scoped<fn(&'s())->Child>>;
impl<'s> Tree<'s> {
    fn new(s:&'s str)->Self{Self{child:Child(s),children:vec![]}}
}
fn narrow<'a:'b,'b>(v:Tree<'a>)->Tree<'b>{v}
fn main(){let mut root=Tree::new("root");root.children.push(Tree::new("leaf"));let cloned=narrow(root.clone());assert_eq!(cloned.children[0].child.0,"leaf");println!("{cloned:?}");}
