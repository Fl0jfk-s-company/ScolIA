package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeParseException

// ---------- Examens, centre d'examen : la chaîne des sujets nationaux (socle 38, lot EX16, EXA-402 à 405) ----------
// Sources : `ent-db/src/examens_ex16.rs` (`SuiviCentre`, `ChaineEpreuve`, `ReceptionSujets`, `OuvertureEnveloppes`,
// `RemiseCopies`, `LigneTableauBord`), `ent-api/src/examens_ex16.rs` et `GET /personnel/search` (choix des témoins). Personnel qui
// a le droit `examens.session_gerer`. Le serveur décide de tout : l'ordre imposé de la chaîne (réception, puis ouverture des
// enveloppes, puis remise des copies), les deux témoins distincts, l'observation obligatoire si les scellés ne sont pas intacts.
// Chaque étape est un procès-verbal : elle ne s'enregistre qu'après confirmation explicite, avec les deux témoins nommés. La
// réception des listes de l'autorité, la purge et les registres RGPD restent sur le web (D-003). Rien n'est gardé hors ligne.

@Serializable
data class LigneTableauBordExamens(
    @SerialName("session_id") val sessionId: String,
    val titre: String,
    /** `centre_national` pour une session de centre d'examen. */
    val nature: String = "",
    val etat: String = "",
    val du: String = "",
    val au: String = "",
    val prete: Boolean = false,
    val problemes: List<String> = emptyList(),
)

@Serializable
data class TableauBordExamens(val lignes: List<LigneTableauBordExamens> = emptyList())

@Serializable
data class ChaineEpreuveCentre(
    @SerialName("epreuve_id") val epreuveId: String,
    val libelle: String,
    /** Instant `AAAA-MM-JJTHH:MM:SSZ`. */
    val debut: String = "",
    @SerialName("recu_le") val recuLe: String? = null,
    val coffre: String? = null,
    @SerialName("ouverte_le") val ouverteLe: String? = null,
    @SerialName("scelles_intacts") val scellesIntacts: Boolean? = null,
    val observation: String? = null,
    @SerialName("remis_le") val remisLe: String? = null,
    @SerialName("nombre_copies") val nombreCopies: Int? = null,
    /** `a_recevoir`, `a_ouvrir`, `a_remettre`, `terminee` : calculé par le serveur. */
    val etape: String,
)

@Serializable
data class SuiviCentreExamens(
    @SerialName("session_id") val sessionId: String,
    val titre: String,
    val du: String = "",
    val au: String = "",
    @SerialName("candidats_exterieurs") val candidatsExterieurs: Long = 0,
    @SerialName("surveillants_convoques") val surveillantsConvoques: Long = 0,
    val purgee: Boolean = false,
    val epreuves: List<ChaineEpreuveCentre> = emptyList(),
)

/** Un membre du personnel proposé comme témoin (`GET /personnel/search`). */
@Serializable
data class TemoinPossible(
    @SerialName("user_id") val userId: String,
    val label: String = "",
    val role: String = "",
)

@Serializable
data class ReceptionSujetsCorps(
    @SerialName("recu_le") val recuLe: String,
    val coffre: String,
    @SerialName("temoin_1") val temoin1: String,
    @SerialName("temoin_2") val temoin2: String,
)

@Serializable
data class OuvertureEnveloppesCorps(
    @SerialName("ouverte_le") val ouverteLe: String,
    @SerialName("temoin_1") val temoin1: String,
    @SerialName("temoin_2") val temoin2: String,
    @SerialName("scelles_intacts") val scellesIntacts: Boolean,
    val observation: String? = null,
)

@Serializable
data class RemiseCopiesCorps(
    @SerialName("remis_le") val remisLe: String,
    @SerialName("nombre_copies") val nombreCopies: Int,
    @SerialName("remis_a") val remisA: String,
)

@Serializable
data class CreeCentre(val id: String)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object ExamensCentre {
    const val PREFIXE_CHEMINS = "/examens/centre/"
    const val COFFRE_MAX = 80
    const val OBSERVATION_MAX = 300
    const val DESTINATAIRE_MAX = 120
    const val COPIES_MAX = 5000
    const val NATURE_CENTRE = "centre_national"

    val MODULE = Module("EXAMENS_CENTRE", "Centre d'examen", 264, "liste")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("examens.session_gerer") }

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")

    fun jour(iso: String): String = if (iso.length >= 10) "${iso.substring(8, 10)}/${iso.substring(5, 7)}/${iso.substring(0, 4)}" else iso

    /** Les sessions de centre d'examen du tableau de bord, la plus proche d'abord. */
    fun sessionsCentre(t: TableauBordExamens): List<LigneTableauBordExamens> =
        t.lignes.filter { it.nature == NATURE_CENTRE }.sortedWith(compareBy({ it.du }, { it.titre }))

    fun libelleSession(l: LigneTableauBordExamens): String = "${l.titre} · du ${jour(l.du)} au ${jour(l.au)}"

    fun libelleProbleme(code: String): String = when (code) {
        "sans_epreuve" -> "Aucune épreuve"
        "epreuve_sans_salle" -> "Épreuve sans salle"
        "salle_sans_responsable" -> "Salle sans responsable"
        "incident_ouvert" -> "Incident ouvert"
        else -> code
    }

    fun libelleEtape(e: String): String = when (e) {
        "a_recevoir" -> "Sujets à recevoir"
        "a_ouvrir" -> "Enveloppes à ouvrir"
        "a_remettre" -> "Copies à remettre"
        "terminee" -> "Chaîne terminée"
        else -> e
    }

    /** Prochaine action de la chaîne, dans l'ordre imposé par le serveur ; `null` quand elle est finie. */
    fun prochaineAction(e: ChaineEpreuveCentre): String? = when (e.etape) {
        "a_recevoir" -> "reception"
        "a_ouvrir" -> "ouverture"
        "a_remettre" -> "bordereau"
        else -> null
    }

    fun libelleAction(a: String): String = when (a) {
        "reception" -> "Enregistrer la réception des sujets"
        "ouverture" -> "Enregistrer l'ouverture des enveloppes"
        "bordereau" -> "Enregistrer la remise des copies"
        else -> a
    }

    /** Heure de Paris d'un instant `…Z` : `jj/mm à HHhMM`. */
    fun quand(instant: String): String =
        try {
            val l = java.time.Instant.parse(instant).atZone(PARIS)
            "%02d/%02d à %02dh%02d".format(l.dayOfMonth, l.monthValue, l.hour, l.minute)
        } catch (e: DateTimeParseException) {
            instant
        }

    /** Ce qui est déjà tracé pour une épreuve, une ligne par étape faite. */
    fun traces(e: ChaineEpreuveCentre): List<String> = buildList {
        e.recuLe?.let { add("Sujets reçus le ${quand(it)}" + (e.coffre?.takeIf { c -> c.isNotBlank() }?.let { c -> " (coffre : $c)" } ?: "")) }
        e.ouverteLe?.let {
            add("Enveloppes ouvertes le ${quand(it)}" + if (e.scellesIntacts == false) " : scellés non intacts" + (e.observation?.let { o -> " (« $o »)" } ?: "") else " : scellés intacts")
        }
        e.remisLe?.let { add("Copies remises le ${quand(it)}" + (e.nombreCopies?.let { n -> " : $n copie${if (n > 1) "s" else ""}" } ?: "")) }
    }

    /**
     * Instant UTC (`AAAA-MM-JJTHH:MM:SSZ`) d'un jour et d'une heure saisis à l'heure de Paris (`AAAA-MM-JJ`, `HH:MM`).
     * `null` si la saisie est invalide : le bouton reste inactif.
     */
    fun instant(jour: String, heure: String): String? =
        try {
            val h = LocalTime.parse(heure.trim().replace('h', ':').let { if (it.length == 4 && it[1] == ':') "0$it" else it })
            LocalDateTime.of(LocalDate.parse(jour.trim()), h).atZone(PARIS).toInstant().toString()
        } catch (e: DateTimeParseException) {
            null
        }

    /** Ajoute ou retire un témoin de la sélection ; deux au plus, jamais deux fois la même personne. */
    fun basculerTemoin(choisis: List<TemoinPossible>, t: TemoinPossible): List<TemoinPossible> =
        when {
            choisis.any { it.userId == t.userId } -> choisis.filterNot { it.userId == t.userId }
            choisis.size >= 2 -> choisis
            else -> choisis + t
        }

    private fun texteOk(t: String, max: Int) = t.isNotEmpty() && t.length <= max && t.none { it.isISOControl() }

    fun corpsReception(instant: String?, coffre: String, temoins: List<TemoinPossible>): ReceptionSujetsCorps? {
        val c = coffre.trim()
        if (instant == null || !texteOk(c, COFFRE_MAX) || temoins.size != 2 || temoins[0].userId == temoins[1].userId) return null
        return ReceptionSujetsCorps(instant, c, temoins[0].userId, temoins[1].userId)
    }

    fun corpsOuverture(instant: String?, scellesIntacts: Boolean, observation: String, temoins: List<TemoinPossible>): OuvertureEnveloppesCorps? {
        val o = observation.trim()
        if (instant == null || temoins.size != 2 || temoins[0].userId == temoins[1].userId) return null
        if (o.isNotEmpty() && !texteOk(o, OBSERVATION_MAX)) return null
        if (!scellesIntacts && o.isEmpty()) return null
        return OuvertureEnveloppesCorps(instant, temoins[0].userId, temoins[1].userId, scellesIntacts, o.ifEmpty { null })
    }

    fun corpsBordereau(instant: String?, copies: String, remisA: String): RemiseCopiesCorps? {
        val n = copies.trim().toIntOrNull()
        val a = remisA.trim()
        if (instant == null || n == null || n !in 0..COPIES_MAX || !texteOk(a, DESTINATAIRE_MAX)) return null
        return RemiseCopiesCorps(instant, n, a)
    }

    /** Recherche de témoin telle que le serveur la recevra : une ligne, bornée. */
    fun recherche(saisie: String): String = buildString { saisie.forEach { c -> append(if (c.isISOControl()) ' ' else c) } }.trim().take(100)

    fun intention(action: String, epreuveId: String): String = "examens-centre-$action:$epreuveId"
}

// ---------- Appels ----------

suspend fun ApiClient.tableauBordExamens(): TableauBordExamens = get("/examens/tableau-de-bord", TableauBordExamens.serializer())

suspend fun ApiClient.suiviCentreExamens(sessionId: String): SuiviCentreExamens =
    get("/examens/centre/sessions/${ApiClient.seg(sessionId)}/suivi", SuiviCentreExamens.serializer())

suspend fun ApiClient.temoinsPossibles(recherche: String): List<TemoinPossible> =
    get("/personnel/search?q=${ApiClient.q(recherche)}", ListSerializer(TemoinPossible.serializer()))

suspend fun ApiClient.recevoirSujetsCentre(epreuveId: String, corps: ReceptionSujetsCorps, cle: String? = null): CreeCentre =
    post("/examens/centre/epreuves/${ApiClient.seg(epreuveId)}/reception", json.encodeToString(ReceptionSujetsCorps.serializer(), corps), CreeCentre.serializer(), cle = cle)

suspend fun ApiClient.ouvrirEnveloppesCentre(epreuveId: String, corps: OuvertureEnveloppesCorps, cle: String? = null): CreeCentre =
    post("/examens/centre/epreuves/${ApiClient.seg(epreuveId)}/ouverture", json.encodeToString(OuvertureEnveloppesCorps.serializer(), corps), CreeCentre.serializer(), cle = cle)

suspend fun ApiClient.remettreCopiesCentre(epreuveId: String, corps: RemiseCopiesCorps, cle: String? = null): CreeCentre =
    post("/examens/centre/epreuves/${ApiClient.seg(epreuveId)}/bordereau", json.encodeToString(RemiseCopiesCorps.serializer(), corps), CreeCentre.serializer(), cle = cle)
