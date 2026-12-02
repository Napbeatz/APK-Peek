/* APK Peek — applies language, colors and motion before the page paints, so nothing flickers */
(function(){var r=document.documentElement;try{
  var g=function(k,d){var v=localStorage.getItem('ap.'+k);return v==null?d:JSON.parse(v)};
  var l=g('lang','auto');if(l==='auto')l=/^ar\b/i.test(navigator.language||'')?'ar':'en';
  r.lang=l;r.dir=l==='ar'?'rtl':'ltr';
  var t=g('look','auto'),m=g('motion','auto');
  var dark=t==='auto'?matchMedia('(prefers-color-scheme: dark)').matches:t==='dark';
  r.dataset.theme=dark?'dark':'light';
  if(m==='calm'||(m==='auto'&&matchMedia('(prefers-reduced-motion: reduce)').matches))r.classList.add('calm');
}catch(e){r.dataset.theme='dark'}})();
