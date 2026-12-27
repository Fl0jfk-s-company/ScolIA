package fr.scolia.mobile.app.ui

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import fr.scolia.mobile.app.R

/**
 * Jetons « Académie » : mêmes valeurs que `ent-rust/web/crates/ent-web-ui/style/ui.css`
 * (source : docs/DESIGN_SYSTEM_SCOLIA.md). Ne pas modifier une valeur ici sans la changer dans ui.css.
 */
object Academie {
    val Marbre = Color(0xFFF3F0E8)
    val MarbreCarrare = Color(0xFFF6F3EC)
    val Albatre = Color(0xFFFFFFFF)
    val Basalte = Color(0xFF1E2024)
    val Pierre = Color(0xFF5A564C)
    val Lapis = Color(0xFF23397A)
    val Or = Color(0xFFA9843F)
    val Bronze = Color(0xFF7A5C30)
    val Veine = Color(0xFFCFC8B8)
    val Present = Color(0xFF3F6B45)
    val Absent = Color(0xFF8A3B1E)
    val Retard = Color(0xFF8A5A00)
    val Justifie = Color(0xFF6B2D5C)

    /** Coins à 4 dp partout. */
    const val RAYON_DP = 4

    val clair: ColorScheme = lightColorScheme(
        primary = Basalte, onPrimary = Marbre,
        secondary = Lapis, onSecondary = Albatre,
        tertiary = Bronze, onTertiary = Albatre,
        background = Marbre, onBackground = Basalte,
        surface = Albatre, onSurface = Basalte,
        surfaceVariant = MarbreCarrare, onSurfaceVariant = Pierre,
        outline = Veine, error = Absent, onError = Albatre,
    )

    val sombre: ColorScheme = darkColorScheme(
        primary = MarbreCarrare, onPrimary = Basalte,
        secondary = Color(0xFF8FA6E8), tertiary = Color(0xFFD2AE74),
        background = Color(0xFF14161A), onBackground = Marbre,
        surface = Basalte, onSurface = Marbre,
        surfaceVariant = Color(0xFF25282D), onSurfaceVariant = Color(0xFFB5AFA2),
        outline = Color(0xFF4A4D54), error = Color(0xFFE59A7A),
    )

    // Polices embarquées dans res/font (DESIGN_SYSTEM_SCOLIA.md §2) ; licences OFL dans assets/licences.
    val Inter = FontFamily(
        Font(R.font.inter_regular, FontWeight.Normal),
        Font(R.font.inter_medium, FontWeight.Medium),
        Font(R.font.inter_semibold, FontWeight.SemiBold),
    )
    val Cormorant = FontFamily(
        Font(R.font.cormorant_garamond_semibold, FontWeight.SemiBold),
        Font(R.font.cormorant_garamond_medium_italic, FontWeight.Medium, FontStyle.Italic),
    )
    val Cinzel = FontFamily(Font(R.font.cinzel_semibold, FontWeight.SemiBold))
    val SourceSerif = FontFamily(
        Font(R.font.source_serif_regular, FontWeight.Normal),
        Font(R.font.source_serif_italic, FontWeight.Normal, FontStyle.Italic),
    )

    private fun TextStyle.titre(taille: Int, ligne: Int) =
        copy(fontFamily = Cormorant, fontWeight = FontWeight.SemiBold, fontSize = taille.sp, lineHeight = ligne.sp, letterSpacing = 0.sp)

    private fun TextStyle.texte() = copy(fontFamily = Inter)

    /**
     * Titres en Cormorant Garamond (agrandi : son œil est petit), interface en Inter. Les tailles restent en `sp` :
     * le réglage « taille du texte » du système est respecté.
     */
    val typographie: Typography = Typography().let { t ->
        t.copy(
            displayLarge = t.displayLarge.titre(60, 64),
            displayMedium = t.displayMedium.titre(50, 56),
            displaySmall = t.displaySmall.titre(40, 46),
            headlineLarge = t.headlineLarge.titre(36, 42),
            headlineMedium = t.headlineMedium.titre(32, 38),
            headlineSmall = t.headlineSmall.titre(28, 34),
            titleLarge = t.titleLarge.titre(26, 32),
            titleMedium = t.titleMedium.texte(),
            titleSmall = t.titleSmall.texte(),
            bodyLarge = t.bodyLarge.texte(),
            bodyMedium = t.bodyMedium.texte(),
            bodySmall = t.bodySmall.texte(),
            labelLarge = t.labelLarge.texte(),
            labelMedium = t.labelMedium.texte(),
            labelSmall = t.labelSmall.texte(),
        )
    }
}
