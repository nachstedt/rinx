package net.sourceforge.plantuml.klimt.font;

import java.awt.Font;
import java.io.File;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.net.URL;
import java.net.URLClassLoader;
import java.util.Arrays;
import java.util.Set;
import java.util.TreeSet;

/**
 * Tests {@link FontStack}, run by {@code main} so that no test framework becomes a dependency.
 *
 * <p>{@code FONT_FILES} lists the bundled font files and {@code PLANTUML_JAR} names the jar.
 */
public final class FontStackTest {

  private FontStackTest() {}

  public static void main(String[] args) throws Exception {
    missingFontsDirectoryIsAnError();
    System.setProperty(FontStack.FONTS_PROPERTY, fontsDirectory());

    logicalFontsAreTheBundledFamilies();
    unknownFontIsTheBundledSansSerif();
    stylesHaveTheirOwnFace();
    legacyStyleFlagsSelectTheSameFaces();
    fontHasTheRequestedSize();
    firstFamilyDisplayingTheTextIsUsed();
    svgNamesTheRequestedFamily();
    stacksAreEqualByDefinition();
    everyMemberOfThePlantUmlClassExists();
  }

  private static void missingFontsDirectoryIsAnError() {
    // Given no directory of fonts
    FontStack stack = FontStack.build("Serif");
    // When a font is asked for, then it fails instead of using the host's
    try {
      stack.getFont("text", UFontFace.normal(), 12);
    } catch (IllegalStateException expected) {
      return;
    }
    throw new AssertionError("a font without a fonts directory");
  }

  private static void logicalFontsAreTheBundledFamilies() {
    assertFace("DejaVu Sans", "SansSerif", UFontFace.normal());
    assertFace("DejaVu Sans", "Dialog", UFontFace.normal());
    assertFace("DejaVu Serif", "serif", UFontFace.normal());
    assertFace("DejaVu Sans Mono", "Monospaced", UFontFace.normal());
    assertFace("DejaVu Sans Mono", "\"Courier\"", UFontFace.normal());
    assertFace("DejaVu Sans Mono", "DejaVu Sans Mono", UFontFace.normal());
  }

  private static void unknownFontIsTheBundledSansSerif() {
    assertFace("DejaVu Sans", "Arial", UFontFace.normal());
    assertFace("DejaVu Sans", "", UFontFace.normal());
    assertFace("DejaVu Sans", ",", UFontFace.normal());
  }

  private static void stylesHaveTheirOwnFace() {
    assertFace("DejaVu Sans Bold", "SansSerif", UFontFace.bold());
    assertFace("DejaVu Sans Oblique", "SansSerif", UFontFace.italic());
    assertFace("DejaVu Sans Bold Oblique", "SansSerif", UFontFace.boldItalic());
    assertFace("DejaVu Serif Bold Italic", "Serif", UFontFace.boldItalic());
    assertFace("DejaVu Sans Mono Bold", "Monospaced", UFontFace.bold());
    // Java draws a semi-bold weight with the plain face of a family lacking it.
    assertFace("DejaVu Sans", "SansSerif", UFontFace.normal().withWeight(600));
  }

  private static void legacyStyleFlagsSelectTheSameFaces() {
    // Given a stack
    FontStack stack = FontStack.build("Serif");
    // When a font is asked for by Java's style flags
    Font font = stack.getFont("text", Font.BOLD | Font.ITALIC, 12);
    // Then it is the face of that style
    assertEquals("DejaVu Serif Bold Italic", font.getFontName());
  }

  private static void fontHasTheRequestedSize() {
    // Given a stack, when a font of 17 points is asked for
    Font font = FontStack.build("SansSerif").getFont("text", UFontFace.normal(), 17);
    // Then it has that size
    assertEquals(17, font.getSize());
  }

  private static void firstFamilyDisplayingTheTextIsUsed() {
    // Given a stack whose first family lacks Arabic letters, which the second has
    FontStack stack = FontStack.build("Serif, SansSerif");
    String arabic = "\u0633\u0644\u0627\u0645";
    // When fonts for Latin, Arabic and undisplayable text are asked for
    String latinFace = stack.getFont("text", UFontFace.normal(), 12).getFontName();
    String arabicFace = stack.getFont(arabic, UFontFace.normal(), 12).getFontName();
    String hanFace = stack.getFont("\u6f22", UFontFace.normal(), 12).getFontName();
    // Then each is the first family with the glyphs, or else the first
    assertEquals("DejaVu Serif", latinFace);
    assertEquals("DejaVu Sans", arabicFace);
    assertEquals("DejaVu Serif", hanFace);
    assertEquals(0, stack.canDisplayUpTo(0, arabic));
    assertEquals(-1, stack.canDisplayUpTo(1, arabic));
  }

  private static void svgNamesTheRequestedFamily() {
    assertEquals("sans-serif", FontStack.build("SansSerif").getSvgFamily());
    assertEquals("serif", FontStack.build("Serif").getSvgFamily());
    assertEquals("monospace", FontStack.build("Monospaced").getSvgFamily());
    assertEquals("'Noto Sans', Arial", FontStack.build("\"Noto Sans\", Arial").getSvgFamily());
    assertEquals("Arial", FontStack.build("Arial").getFullDefinition());
  }

  private static void stacksAreEqualByDefinition() {
    // Given two stacks of one definition, then they are equal, and to no other
    FontStack stack = FontStack.build("Arial");
    assertEquals(stack, FontStack.build("Arial"));
    assertEquals(stack.hashCode(), FontStack.build("Arial").hashCode());
    assertEquals(false, stack.equals(FontStack.build("Serif")));
    assertEquals("FontStack[Arial]", stack.toString());
  }

  /** Fails when a PlantUML upgrade adds to the class this one stands in for. */
  private static void everyMemberOfThePlantUmlClassExists() throws Exception {
    // Given PlantUML's own class, loaded from the jar alone
    URL[] jar = {new File(System.getenv("PLANTUML_JAR")).toURI().toURL()};
    try (URLClassLoader loader =
        new URLClassLoader(jar, ClassLoader.getSystemClassLoader().getParent())) {
      Class<?> original = loader.loadClass(FontStack.class.getName());
      // When its public methods are compared with the ones here
      Set<String> missing = publicMethods(original);
      missing.removeAll(publicMethods(FontStack.class));
      // Then none is missing
      assertEquals(new TreeSet<String>(), missing);
    }
  }

  private static Set<String> publicMethods(Class<?> type) {
    Set<String> methods = new TreeSet<>();
    for (Method method : type.getDeclaredMethods()) {
      if (Modifier.isPublic(method.getModifiers())) {
        methods.add(method.toString().replace(" final ", " "));
      }
    }
    return methods;
  }

  private static String fontsDirectory() {
    return Arrays.stream(System.getenv("FONT_FILES").split(" "))
        .filter(file -> file.endsWith(".ttf"))
        .map(file -> new File(file).getParent())
        .findFirst()
        .orElseThrow(() -> new AssertionError("no font files"));
  }

  private static void assertFace(String expected, String definition, UFontFace face) {
    Font font = FontStack.build(definition).getFont("text", face, 12);
    assertEquals(expected, font.getFontName());
  }

  private static void assertEquals(Object expected, Object actual) {
    if (!expected.equals(actual)) {
      throw new AssertionError("expected " + expected + ", got " + actual);
    }
  }
}
