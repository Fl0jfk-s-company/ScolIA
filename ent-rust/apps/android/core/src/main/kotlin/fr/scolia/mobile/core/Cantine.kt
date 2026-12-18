package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Clock
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.ZoneId
import java.time.temporal.TemporalAdjusters

// ---------- Menus de la cantine, côté famille et élève (socle 40 : restauration) ----------
// Source : `ent-api/src/dto.rs` (`MenuCantineDto`), `GET /menus-cantine?debut=&fin=`. **Lecture seule** : la saisie et la
// publication des menus sont réservées à l'intendance (web). Le serveur ne rend à une famille ou à un élève que les menus
// publiés ; le client filtre quand même (défense en profondeur). Aucune règle métier ici.

/** Le menu d'un jour (`jour` = date ISO `2026-12-14`). */
@Serializable
data class MenuCantine(
    val id: String,
    val jour: String,
    val entree: String = "",
    val plat: String = "",
    val dessert: String = "",
    val notes: String = "",
    val publie: Boolean = true,
)

/** Logique d'écran pure (testée hors Android). Dates en français sans dépendre de la langue de l'appareil. */
object Cantine {
    const val PREFIXE_CHEMINS = "/menus-cantine"

    const val MENTION = "Les menus sont publiés par l'établissement et peuvent changer ; seuls les menus publiés sont affichés."

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val JOURS = listOf("Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche")
    private val MOIS = listOf(
        "janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre",
    )

    /** Jour courant à Paris. */
    fun aujourdhui(horloge: Clock = Clock.system(PARIS)): LocalDate = LocalDate.now(horloge.withZone(PARIS))

    /** Chemin de lecture d'une période (bornes incluses). */
    fun chemin(debut: String, fin: String) = "$PREFIXE_CHEMINS?debut=$debut&fin=$fin"

    /** Lundi de la semaine de `jour`, décalé de `decalage` semaines. */
    fun lundi(jour: LocalDate, decalage: Int = 0): LocalDate =
        jour.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY)).plusWeeks(decalage.toLong())

    /** Bornes ISO (lundi, dimanche) de la semaine. */
    fun semaine(jour: LocalDate, decalage: Int = 0): Pair<String, String> {
        val l = lundi(jour, decalage)
        return l.toString() to l.plusDays(6).toString()
    }

    private fun lire(iso: String): LocalDate? = runCatching { LocalDate.parse(iso.take(10)) }.getOrNull()

    /** « Lundi 14 décembre » ; la chaîne d'origine si elle est illisible. */
    fun libelleJour(iso: String): String {
        val d = lire(iso) ?: return iso
        return "${JOURS[d.dayOfWeek.value - 1]} ${d.dayOfMonth} ${MOIS[d.monthValue - 1]}"
    }

    /** « Semaine du 14 au 20 décembre » ou « Semaine du 28 décembre au 3 janvier ». */
    fun libelleSemaine(debut: String): String {
        val d = lire(debut) ?: return debut
        val f = d.plusDays(6)
        return if (d.month == f.month) {
            "Semaine du ${d.dayOfMonth} au ${f.dayOfMonth} ${MOIS[f.monthValue - 1]}"
        } else {
            "Semaine du ${d.dayOfMonth} ${MOIS[d.monthValue - 1]} au ${f.dayOfMonth} ${MOIS[f.monthValue - 1]}"
        }
    }

    /** Menus publiés, par jour croissant (un seul menu par jour : le dernier reçu l'emporte). */
    fun publies(l: List<MenuCantine>): List<MenuCantine> =
        l.filter { it.publie }.associateBy { it.jour.take(10) }.values.sortedBy { it.jour.take(10) }

    /** Lignes courtes d'un menu (les parties vides sont omises). */
    fun lignes(m: MenuCantine): List<String> = buildList {
        m.entree.trim().takeIf { it.isNotEmpty() }?.let { add("Entrée : $it") }
        m.plat.trim().takeIf { it.isNotEmpty() }?.let { add("Plat : $it") }
        m.dessert.trim().takeIf { it.isNotEmpty() }?.let { add("Dessert : $it") }
        m.notes.trim().takeIf { it.isNotEmpty() }?.let { add(it) }
    }
}

// ---------- Appels ----------

/** `GET /menus-cantine?debut=&fin=` : les menus de la période. */
suspend fun ApiClient.menusCantine(debut: String, fin: String): List<MenuCantine> =
    get(Cantine.chemin(debut, fin), ListSerializer(MenuCantine.serializer()))

// ---------- Module (registre) ----------

/** Menus de la cantine (socle 40) : la semaine, jour par jour ; lecture, pour les élèves et les familles. */
val MODULE_CANTINE = Module("CANTINE", "Menus de la cantine", 201, "liste")

val DECLARATION_CANTINE = declarer(MODULE_CANTINE) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }
