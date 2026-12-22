package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Colles du jour, côté colleur de CPGE (socle 51, lot PBA4 mobile) ----------
// Sources : `ent-api/src/postbac.rs` (`ColleDto`, `NoteDto`, `NoteBody`), `ent-db/src/postbac_pba4.rs`
// (`GET /postbac/cpge/colles`, `GET /postbac/cpge/colles/{id}/membres`, `GET|POST /postbac/cpge/colles/{id}/notes`). Le colleur voit
// SES colles du jour (la coordination voit toutes les colles : le serveur filtre), la liste des élèves du trinôme, et note chacun.
// Le serveur juge (R-PBA : une note est comprise entre 0 et 20, un absent n'a pas de note, chaque saisie est une version : la
// valeur courante est la dernière). **Aucun cache hors ligne** : un geste qui n'est pas parti le dit et, rejoué, ne se crée pas deux fois
// (clé d'idempotence). Le report d'une colle (motif, nouveau créneau, remplaçant) engage la coordination et reste sur le web.

@Serializable
data class ColleDuJour(
    val id: String,
    @SerialName("trinome_id") val trinomeId: String,
    @SerialName("matiere_id") val matiereId: String,
    @SerialName("matiere_libelle") val matiereLibelle: String? = null,
    @SerialName("creneau_debut") val creneauDebut: String,
    @SerialName("duree_minutes") val dureeMinutes: Int,
    @SerialName("salle_id") val salleId: String? = null,
    val etat: String,
)

@Serializable
data class MembreColle(@SerialName("id") val eleveId: String, val libelle: String)

@Serializable
data class NoteColle(
    @SerialName("eleve_id") val eleveId: String,
    val version: Int,
    val absent: Boolean = false,
    val note: Double? = null,
    val appreciation: String? = null,
)

@Serializable
data class NoteColleBody(
    @SerialName("eleve_id") val eleveId: String,
    val note: Double? = null,
    val absent: Boolean = false,
    val appreciation: String? = null,
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ColleCpge {
    const val APPRECIATION_MAX = 600
    private val HEURE: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm").withZone(ZoneId.of("Europe/Paris"))

    fun heure(iso: String): String = runCatching { HEURE.format(Instant.parse(iso)) }.getOrDefault(iso)

    /** Jour de Paris d'aujourd'hui, « AAAA-MM-JJ ». */
    fun aujourdhui(maintenant: Instant = Instant.now()): String = maintenant.atZone(ZoneId.of("Europe/Paris")).toLocalDate().toString()

    /** Jour décalé de `delta` jours (« AAAA-MM-JJ ») ; le jour d'origine s'il est illisible. */
    fun decaler(jour: String, delta: Long): String = runCatching { LocalDate.parse(jour).plusDays(delta).toString() }.getOrDefault(jour)

    /** « Aujourd'hui », « Hier », « Demain » ou « Lundi 10 mars ». */
    fun libelleJour(jour: String, aujourdhui: String): String = when (jour) {
        aujourdhui -> "Aujourd'hui"
        decaler(aujourdhui, -1) -> "Hier"
        decaler(aujourdhui, 1) -> "Demain"
        else -> MonColloscope.libelleJour(jour)
    }

    /** Dans l'ordre de la journée ; une colle reportée ou annulée n'est jamais rendue par la route. */
    fun ordonner(l: List<ColleDuJour>) = l.sortedBy { runCatching { Instant.parse(it.creneauDebut) }.getOrDefault(Instant.EPOCH) }

    fun titre(c: ColleDuJour) = "${c.matiereLibelle?.takeIf { it.isNotBlank() } ?: "Colle"} · ${heure(c.creneauDebut)}"

    fun detail(c: ColleDuJour) = "${Examens.duree(c.dureeMinutes)} · ${libelleEtat(c.etat)}"

    fun libelleEtat(e: String) = when (e) {
        "prevue" -> "À faire"
        "faite" -> "Faite"
        else -> e
    }

    /** « 14,5/20 », « Absent », ou « Pas encore noté ». */
    fun libelleNote(n: NoteColle?): String {
        if (n == null) return "Pas encore noté"
        if (n.absent) return "Absent"
        val v = n.note ?: return "Pas encore noté"
        val texte = if (v % 1.0 == 0.0) v.toInt().toString() else "%.1f".format(java.util.Locale.FRANCE, v)
        return "$texte/20"
    }

    /** Dernière version de chaque élève (le serveur peut rendre l'historique). */
    fun noteCourante(eleveId: String, l: List<NoteColle>): NoteColle? = l.filter { it.eleveId == eleveId }.maxByOrNull { it.version }

    /** Lit une note saisie au clavier français ou anglais (« 14,5 »). `null` si illisible. */
    fun lireNote(texte: String): Double? = texte.trim().replace(',', '.').toDoubleOrNull()

    /** Message d'erreur de saisie, ou `null` si la saisie est acceptable (le serveur recontrôle tout). */
    fun erreurSaisie(texte: String, absent: Boolean, appreciation: String): String? = when {
        appreciation.trim().length > APPRECIATION_MAX -> "L'appréciation est trop longue."
        absent -> null
        texte.isBlank() -> "Saisis une note ou marque l'élève absent."
        lireNote(texte) == null -> "La note doit être un nombre."
        lireNote(texte)!! !in 0.0..20.0 -> "La note est comprise entre 0 et 20."
        else -> null
    }

    fun corps(eleveId: String, texte: String, absent: Boolean, appreciation: String) = NoteColleBody(
        eleveId = eleveId,
        note = if (absent) null else lireNote(texte),
        absent = absent,
        appreciation = appreciation.trim().ifEmpty { null },
    )

    /** Clé d'idempotence : le même geste rejoué après une coupure ne crée pas de doublon. */
    fun intention(colle: String, c: NoteColleBody) = "colle-note:$colle:${c.eleveId}:${c.absent}:${c.note}:${c.appreciation ?: ""}"
}

// ---------- Appels ----------

/** `GET /postbac/cpge/colles` : les colles du jour (jour de Paris par défaut côté serveur ; `jour` = « AAAA-MM-JJ » pour un autre jour). */
suspend fun ApiClient.mesCollesDuJour(jour: String? = null): List<ColleDuJour> =
    get(if (jour == null) "/postbac/cpge/colles" else "/postbac/cpge/colles?jour=${ApiClient.q(jour)}", ListSerializer(ColleDuJour.serializer()))

suspend fun ApiClient.membresColle(colleId: String): List<MembreColle> =
    get("/postbac/cpge/colles/${ApiClient.seg(colleId)}/membres", ListSerializer(MembreColle.serializer()))

suspend fun ApiClient.notesColle(colleId: String): List<NoteColle> =
    get("/postbac/cpge/colles/${ApiClient.seg(colleId)}/notes", ListSerializer(NoteColle.serializer()))

/** Rend le numéro de version créé. */
suspend fun ApiClient.noterColle(colleId: String, corps: NoteColleBody, cle: String? = null): Int =
    post("/postbac/cpge/colles/${ApiClient.seg(colleId)}/notes", json.encodeToString(NoteColleBody.serializer(), corps), Int.serializer(), cle = cle)

// ---------- Module (registre) ----------

/** « Mes colles » (socle 51, PBA4) : le colleur de CPGE voit ses colles du jour et note chaque élève. */
val MODULE_COLLES = Module("COLLES", "Mes colles", 243, "colles")

val DECLARATION_COLLES = declarer(MODULE_COLLES) {
    it.profil == Profil.PERSONNEL && (it.aEtablissement("cpge.colles") || it.aEtablissement("postbac.cpge"))
}
