; Inject Java into <script>...</script> raw_text
((script_element
  (raw_text) @injection.content)
  (#set! injection.language "java"))

; Inject Java into template expressions ({...}, {#if ...}, {:else if ...}, {#each ...})
((raw_expression) @injection.content
  (#set! injection.language "java"))

; Inject CSS into <style>...</style> raw_text
((style_element
  (raw_text) @injection.content)
  (#set! injection.language "css"))
