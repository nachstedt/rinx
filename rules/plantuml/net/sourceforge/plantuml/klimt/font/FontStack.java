package net.sourceforge.plantuml.klimt.font;

import java.awt.Font;
import java.awt.FontFormatException;
import java.io.File;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * The fonts PlantUML measures and draws text with, loaded from the files the build brings.
 *
 * <p>This stands in for the class of the same name in the PlantUML jar, being ahead of it on the
 * class path. PlantUML turns every font name into a Java font here and nowhere else, and its own
 * class asks Java, which looks among the host's fonts. On macOS nothing redirects that: Java
 * ignores {@code fontconfig.properties} there, and {@code GraphicsEnvironment.registerFont}
 * neither replaces a logical font such as {@code SansSerif} nor accepts a family the host has.
 *
 * <p>A name stands for the bundled family Java resolves it to on Linux under the configuration
 * {@code rules/plantuml.bzl} writes: an unknown name gives the sans-serif one. The SVG still names
 * the font the diagram asked for.
 */
public final class FontStack {

  public static final String MONOSPACE = "Monospaced";
  public static final String SANS_SERIF = "SansSerif";
  public static final String SERIF = "Serif";

  /** The system property naming the directory that holds the bundled {@code .ttf} files. */
  static final String FONTS_PROPERTY = "rinx.plantuml.fonts";

  private static final Map<String, Font> LOADED_FACES = new ConcurrentHashMap<>();

  private final String fullDefinition;
  private final List<Family> families;

  private FontStack(String fullDefinition) {
    this.fullDefinition = fullDefinition;
    this.families = parseFamilies(fullDefinition);
  }

  public static FontStack build(String fullDefinition) {
    return new FontStack(fullDefinition);
  }

  public int canDisplayUpTo(int index, String text) {
    return families.get(index).face(false, false).canDisplayUpTo(text);
  }

  public Font getFont(String text, int style, int size) {
    boolean bold = (style & Font.BOLD) != 0;
    boolean italic = (style & Font.ITALIC) != 0;
    return firstFamilyDisplaying(text).face(bold, italic).deriveFont((float) size);
  }

  public Font getFont(String text, UFontFace face, int size) {
    return firstFamilyDisplaying(text)
        .face(face.isBold(), face.isItalic())
        .deriveFont((float) size);
  }

  public String getFullDefinition() {
    return fullDefinition;
  }

  public String getSvgFamily() {
    switch (fullDefinition) {
      case SERIF:
        return "serif";
      case SANS_SERIF:
        return "sans-serif";
      case MONOSPACE:
        return "monospace";
      default:
        return fullDefinition.replace('"', '\'');
    }
  }

  @Override
  public boolean equals(Object other) {
    return other instanceof FontStack
        && fullDefinition.equals(((FontStack) other).fullDefinition);
  }

  @Override
  public int hashCode() {
    return fullDefinition.hashCode();
  }

  @Override
  public String toString() {
    return "FontStack[" + fullDefinition + "]";
  }

  /** The first family with a glyph for all of the text, or else the first one. */
  private Family firstFamilyDisplaying(String text) {
    if (text != null && families.size() > 1) {
      for (Family family : families) {
        if (family.face(false, false).canDisplayUpTo(text) == -1) {
          return family;
        }
      }
    }
    return families.get(0);
  }

  private static List<Family> parseFamilies(String fullDefinition) {
    List<Family> families = new ArrayList<>();
    for (String name : fullDefinition.split(",", -1)) {
      families.add(Family.named(name.replace('"', ' ').trim()));
    }
    return families;
  }

  private static Font loadFace(String name) {
    return LOADED_FACES.computeIfAbsent(name, FontStack::readFace);
  }

  private static Font readFace(String name) {
    String directory = System.getProperty(FONTS_PROPERTY);
    if (directory == null) {
      throw new IllegalStateException("the property " + FONTS_PROPERTY + " is not set");
    }
    File file = new File(directory, name + ".ttf");
    try {
      return Font.createFont(Font.TRUETYPE_FONT, file);
    } catch (IOException e) {
      throw new UncheckedIOException("cannot read the font " + file, e);
    } catch (FontFormatException e) {
      throw new IllegalStateException("not a font: " + file, e);
    }
  }

  /** A bundled font family, with the names of its files. */
  private enum Family {
    SANS("DejaVuSans", "Oblique"),
    SERIF("DejaVuSerif", "Italic"),
    MONO("DejaVuSansMono", "Oblique");

    private final String file;
    private final String italicSuffix;

    Family(String file, String italicSuffix) {
      this.file = file;
      this.italicSuffix = italicSuffix;
    }

    /** The family a name stands for, given as Java's {@code Font.decode} takes it. */
    static Family named(String name) {
      switch (Font.decode(name).getName().toLowerCase(Locale.ENGLISH)) {
        case "monospaced":
        case "dialoginput":
        case "courier":
        case "dejavu sans mono":
          return MONO;
        case "serif":
        case "timesroman":
        case "dejavu serif":
          return SERIF;
        default:
          return SANS;
      }
    }

    Font face(boolean bold, boolean italic) {
      String style = (bold ? "Bold" : "") + (italic ? italicSuffix : "");
      return loadFace(style.isEmpty() ? file : file + "-" + style);
    }
  }
}
