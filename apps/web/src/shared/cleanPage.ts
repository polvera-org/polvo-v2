import { askFirst } from './OpenAddress'
import { webAddress } from './webAddress'

const words = (text: string) => new Set(text.trim().split(/\s+/))

/** What a page is drawn with. Nothing here runs, loads or sends by itself, so a new kind of element stays out. */
const ELEMENTS = words(`
  html head title style body
  a abbr address article aside b bdi bdo big blockquote br button caption center cite code col colgroup data
  datalist dd del details dfn dialog div dl dt em fieldset figcaption figure font footer form h1 h2 h3 h4 h5 h6 header
  hgroup hr i img input ins kbd label legend li main mark menu meter nav ol optgroup option output p pre progress q
  rp rt ruby s samp search section select small span strike strong sub summary sup table tbody td textarea tfoot th
  thead time tr tt u ul var wbr
  svg circle clipPath defs desc ellipse filter foreignObject g image line linearGradient marker mask path pattern
  polygon polyline radialGradient rect stop switch symbol text textPath tspan use view
  feBlend feColorMatrix feComponentTransfer feComposite feConvolveMatrix feDiffuseLighting feDisplacementMap
  feDistantLight feDropShadow feFlood feFuncA feFuncB feFuncG feFuncR feGaussianBlur feImage feMerge feMergeNode
  feMorphology feOffset fePointLight feSpecularLighting feSpotLight feTile feTurbulence
  math annotation annotation-xml maction menclose merror mfenced mfrac mi mmultiscripts mn mo mover mpadded mphantom
  mprescripts mroot mrow ms mspace msqrt mstyle msub msubsup msup mtable mtd mtext mtr munder munderover none semantics
`)

/** Their text is not for a reader. Any other element that is not listed leaves its content in its place. */
const WITH_CONTENT = words('script iframe noframes noembed')

/** In lower case. An address is not here: `href` and `src` are looked at one by one. */
const ATTRIBUTES = words(`
  id class style lang dir title role hidden inert tabindex translate name for type value checked selected disabled
  readonly required multiple placeholder min max step low high optimum maxlength minlength pattern size rows cols wrap
  list label open start reversed datetime alt width height colspan rowspan span scope headers abbr media
  popover popovertarget popovertargetaction
  align valign bgcolor border cellpadding cellspacing color face nowrap
  viewbox preserveaspectratio x y x1 y1 x2 y2 cx cy r rx ry fx fy fr d dx dy points pathlength transform transform-origin
  offset stop-color stop-opacity gradientunits gradienttransform spreadmethod patternunits patterncontentunits
  patterntransform clippathunits maskunits maskcontentunits mask-type markerwidth markerheight markerunits refx refy
  orient rotate textlength lengthadjust startoffset spacing side
  fill fill-opacity fill-rule stroke stroke-width stroke-opacity stroke-linecap stroke-linejoin stroke-dasharray
  stroke-dashoffset stroke-miterlimit vector-effect paint-order opacity visibility display overflow clip-path clip-rule
  mask filter marker-start marker-mid marker-end shape-rendering text-rendering image-rendering color-interpolation
  color-interpolation-filters font-family font-size font-style font-weight font-stretch font-variant letter-spacing
  word-spacing text-anchor text-decoration dominant-baseline alignment-baseline baseline-shift writing-mode
  pointer-events filterunits primitiveunits in in2 result stddeviation mode operator k1 k2 k3 k4 values order
  kernelmatrix divisor bias targetx targety edgemode preservealpha surfacescale diffuseconstant specularconstant
  specularexponent scale xchannelselector ychannelselector azimuth elevation z pointsatx pointsaty pointsatz
  limitingconeangle flood-color flood-opacity lighting-color radius basefrequency numoctaves seed stitchtiles
  tablevalues slope intercept amplitude exponent
  displaystyle scriptlevel mathvariant mathsize mathcolor mathbackground stretchy symmetric fence separator
  lspace rspace minsize maxsize largeop movablelimits accent accentunder linethickness columnalign rowalign
  columnspacing rowspacing columnlines rowlines frame framespacing columnspan depth voffset notation separators close
  encoding
`)
const isKept = (attribute: string) => /^(aria|data)-/.test(attribute) || ATTRIBUTES.has(attribute.toLowerCase())

/** An element with more attributes than this loses them all: removing them one by one takes quadratic time. */
const MOST_ATTRIBUTES = 200
// A form hides these properties behind a control of the same name, so they are read from where elements get them.
const getter = (property: string) => Object.getOwnPropertyDescriptor(Element.prototype, property)!.get!
const attributesOf = getter('attributes')
const localNameOf = getter('localName')
const namespaceOf = getter('namespaceURI')

/**
 * The page for a frame without scripts, as elements: it is read once, here, and never again as text, which another
 * parser could read as another page. Only what is listed stays. A link to the web goes to a tab of Polvo that asks.
 */
export function cleanPage(html: string): Element {
  const page = new DOMParser().parseFromString(html, 'text/html')
  // An `<input name="attributes">` hides that property of its form, and an `<img name>` one of its document. So the
  // app's own document walks the page, and an element is looked at as a copy that is still empty.
  const walk = document.createTreeWalker(page, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT)
  const inert = document.implementation.createHTMLDocument()
  const cleanChildren = () => {
    const made = inert.createDocumentFragment()
    let node = walk.firstChild()
    if (!node) return made
    for (; node; node = walk.nextSibling()) {
      let copy: Node
      if (node instanceof Element && attributesOf.call(node).length > MOST_ATTRIBUTES) {
        // A name that is not listed only has to be one that can be made, so that its content stays in its place.
        const tag = localNameOf.call(node)
        const name = ELEMENTS.has(tag) || WITH_CONTENT.has(tag) ? tag : 'span'
        copy = inert.createElementNS(namespaceOf.call(node), name)
      } else copy = inert.importNode(node, false)
      if (!(copy instanceof Element)) made.append(copy)
      else if (!WITH_CONTENT.has(copy.localName)) {
        const inside = cleanChildren()
        if (ELEMENTS.has(copy.localName)) {
          cleanAttributes(copy)
          copy.append(inside)
          made.append(copy)
        } else made.append(inside)
      }
    }
    walk.parentNode()
    return made
  }
  return cleanChildren().firstElementChild!
}

function cleanAttributes(element: Element) {
  const href = (element.getAttribute('href') ?? element.getAttribute('xlink:href') ?? '').trim()
  const src = element.getAttribute('src')?.trim() ?? ''
  for (const attribute of [...element.attributes]) if (!isKept(attribute.name)) element.removeAttributeNode(attribute)

  // Firefox would open a MathML link in the frame itself, so it is no link anywhere.
  if (element.namespaceURI === 'http://www.w3.org/1998/Math/MathML') return

  const tag = element.localName
  // No password manager gets a field to fill: the frame shares Polvo's origin.
  if (['form', 'input', 'select', 'textarea'].includes(tag)) element.setAttribute('autocomplete', 'off')
  if (tag === 'input' && element.getAttribute('type')?.toLowerCase() === 'password') {
    element.setAttribute('type', 'text')
    element.setAttribute('disabled', '')
    element.removeAttribute('value')
  }
  const isPicture = (address: string) => /^data:image\//i.test(address)
  if (tag === 'img' && isPicture(src)) element.setAttribute('src', src)
  // A place in the page, or a part of a drawing.
  if (href.startsWith('#') || (/^(fe)?image$/i.test(tag) && isPicture(href))) element.setAttribute('href', href)
  const address = tag === 'a' ? webAddress(href) : null
  if (!address) return
  element.setAttribute('href', askFirst(address))
  element.setAttribute('target', '_blank')
  element.setAttribute('rel', 'noopener')
}
