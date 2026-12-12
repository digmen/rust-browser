// эталон вручную: class extends HTMLElement + customElements.define (поведение Chrome: конструктор при createElement и new, attributeChangedCallback)
var log=[];
class MyEl extends HTMLElement{ constructor(){ super(); this.x=1; log.push('ctor') } connectedCallback(){ log.push('conn') } static get observedAttributes(){return ['q']} attributeChangedCallback(n,o,v){ log.push('attr '+n+'='+v) } hi(){ return 'hi' } }
customElements.define('my-el', MyEl);
var b=document.createElement('my-el'); 
console.log(b instanceof MyEl, b.x);
var c=new MyEl(); console.log(c instanceof MyEl, c.x, c.tagName);
b.setAttribute('q','5');
console.log(JSON.stringify(log));
