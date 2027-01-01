package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.time.LocalDateTime

// ---------- Appel de nuit à l'internat (socle 41, lot I10) ----------
// Sources : `ent-types/src/internat_nuit.rs` ; routes `GET/POST /internat/appels`, `GET /internat/appels/{id}`,
// `POST /internat/appels/{id}/pointages`, `/cloture`, `/validation`. Le serveur juge tout (droits, périmètre, liste figée,
// état de l'appel, correction motivée après clôture). Sans réseau, un pointage est gardé sur le téléphone avec l'heure du
// geste, puis envoyé tel quel : le serveur garde cette heure et refuse ce qu'il doit refuser. La correction d'un appel clos
// (motif obligatoire) se fait sur le web. Un élève protégé n'est jamais nommé.

@Serializable
data class AppelNuit(
    val id: String,
    val nuit: String,
    @SerialName("type_appel") val typeAppel: String,
    val perimetre: String = "internat",
    /** `ouvert`, `clos` ou `valide`. */
    val etat: String,
    @SerialName("nb_attendus") val nbAttendus: Int = 0,
    val complement: Int = 0,
)

@Serializable
data class LigneAppelNuit(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String? = null,
    val prenom: String? = null,
    val protege: Boolean = false,
    @SerialName("chambre_code") val chambreCode: String? = null,
    @SerialName("lit_numero") val litNumero: Int? = null,
    val statut: String,
    val marque: String? = null,
    /** Permission particulière de la nuit (INT-258). */
    val permission: String? = null,
    val conflit: Boolean = false,
    @SerialName("renvoi_infirmerie") val renvoiInfirmerie: Boolean = false,
)

@Serializable
data class VueAppelNuit(
    val appel: AppelNuit,
    val lignes: List<LigneAppelNuit> = emptyList(),
    @SerialName("nb_pointes") val nbPointes: Int = 0,
)

/** Corps de `POST /internat/appels`. */
@Serializable
data class OuvertureAppelNuit(
    val nuit: String? = null,
    @SerialName("type_appel") val typeAppel: String,
    val perimetre: String = "internat",
)

/** Corps de `POST /internat/appels/{id}/pointages` ; `a` : heure du geste (ISO 8601, UTC). */
@Serializable
data class PointageNuit(
    @SerialName("eleve_id") val eleveId: String,
    val marque: String,
    val a: String? = null,
)

@Serializable
data class ClotureAppelNuit(
    val appel: AppelNuit,
    @SerialName("cas_ouverts") val casOuverts: List<String> = emptyList(),
)

@Serializable
data class ValidationAppelNuit(
    val appel: AppelNuit,
    val urgence: String = "U1",
    @SerialName("nb_ecarts") val nbEcarts: Int = 0,
    @SerialName("cas_ouverts") val casOuverts: Int = 0,
)

/** Un pointage pas encore accepté par le serveur. */
@Serializable
data class PointageEnAttente(
    val appel: String,
    val eleve: String,
    val marque: String,
    val a: String,
)

/** Bilan d'un envoi des pointages en attente. */
data class EnvoiPointages(val envoyes: Int, val refuses: Int, val restants: Int, val motif: String? = null)

/**
 * Journal local des pointages non envoyés (logique pure). Un seul geste en attente par élève et par appel : le dernier
 * l'emporte. La persistance chiffrée est celle de l'application (`exporter` / `importer`).
 */
class JournalAppelNuit {
    private val json = Json { ignoreUnknownKeys = true }
    private var liste: List<PointageEnAttente> = emptyList()

    fun noter(p: PointageEnAttente) {
        liste = liste.filterNot { it.appel == p.appel && it.eleve == p.eleve } + p
    }

    fun retirer(p: PointageEnAttente) {
        liste = liste.filterNot { it == p }
    }

    fun enAttente(): List<PointageEnAttente> = liste

    fun pour(appel: String): List<PointageEnAttente> = liste.filter { it.appel == appel }

    fun exporter(): String = json.encodeToString(ListSerializer(PointageEnAttente.serializer()), liste)

    fun importer(texte: String) {
        liste = json.decodeFromString(ListSerializer(PointageEnAttente.serializer()), texte)
    }
}

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object InternatAppel {
    val MODULE = Module("INTERNAT_APPEL", "Internat : appel de nuit", 213, "appel")

    val DECLARATION: DeclarationModule =
        declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("internat.appel") }

    const val CHEMIN = "/internat/appels"

    val TYPES: List<Pair<String, String>> = listOf("soir" to "Appel du soir", "matin" to "Appel du matin", "extinction" to "Extinction des feux", "ronde" to "Ronde")

    val MARQUES: List<Pair<String, String>> = listOf(
        "present" to "Présent", "absent" to "Absent", "activite" to "En activité", "infirmerie" to "À l'infirmerie", "parti" to "Parti",
    )

    const val AUCUN_APPEL = "Aucun appel n'est ouvert pour cette nuit."
    const val MENTION_WEB = "La correction d'un appel clos, les cas et la procédure se traitent sur le web."

    fun cheminNuit(nuit: String) = "$CHEMIN?nuit=${ApiClient.q(nuit)}"

    fun cheminVue(id: String) = "$CHEMIN/${ApiClient.seg(id)}"

    fun cheminPointages(id: String) = "${cheminVue(id)}/pointages"

    fun cheminCloture(id: String) = "${cheminVue(id)}/cloture"

    fun cheminValidation(id: String) = "${cheminVue(id)}/validation"

    /** La nuit court de midi à midi : à 0 h 30 comme à 8 h, c'est la nuit commencée la veille. */
    fun nuitEnCours(maintenant: LocalDateTime): String = maintenant.minusHours(12).toLocalDate().toString()

    fun libelleType(code: String) = TYPES.firstOrNull { it.first == code }?.second ?: when (code) {
        "arrivee" -> "Appel d'arrivée"
        "etude" -> "Appel d'étude"
        "rassemblement" -> "Rassemblement"
        else -> "Appel"
    }

    fun libelleEtat(code: String) = when (code) {
        "ouvert" -> "Ouvert"
        "clos" -> "Clos, à valider"
        "valide" -> "Validé"
        else -> code
    }

    /** Un élève que la liste n'attend pas ne peut être que « présent, non attendu ». */
    fun marquesPossibles(statut: String): List<Pair<String, String>> =
        if (statut == "retire" || statut == "non_attendu") listOf("non_attendu_present" to "Présent, non attendu") else MARQUES

    fun libelleMarque(code: String?) = when (code) {
        null -> "Pas encore pointé"
        "non_attendu_present" -> "Présent, non attendu"
        "vu" -> "Vu"
        "retard" -> "En retard"
        else -> MARQUES.firstOrNull { it.first == code }?.second ?: code
    }

    fun nom(l: LigneAppelNuit): String =
        if (l.protege) "Élève protégé" else listOfNotNull(l.prenom, l.nom).joinToString(" ").ifBlank { "Élève" }

    fun lieu(l: LigneAppelNuit): String {
        val c = l.chambreCode?.takeIf { it.isNotBlank() } ?: return "Sans chambre"
        return "Chambre $c" + (l.litNumero?.let { " · lit $it" } ?: "")
    }

    /** Par chambre puis lit puis nom. */
    fun ordonner(l: List<LigneAppelNuit>): List<LigneAppelNuit> =
        l.sortedWith(
            compareBy<LigneAppelNuit> { it.chambreCode ?: "~" }.thenBy { it.litNumero ?: Int.MAX_VALUE }.thenBy { nom(it) }.thenBy { it.eleveId },
        )

    /** La vue avec les pointages gardés sur le téléphone posés par-dessus. */
    fun appliquer(v: VueAppelNuit, attente: List<PointageEnAttente>): VueAppelNuit {
        val parEleve = attente.filter { it.appel == v.appel.id }.associateBy { it.eleve }
        if (parEleve.isEmpty()) return v
        val lignes = v.lignes.map { l -> parEleve[l.eleveId]?.let { l.copy(marque = it.marque) } ?: l }
        return v.copy(lignes = lignes, nbPointes = lignes.count { it.marque != null })
    }

    fun resume(v: VueAppelNuit) = "${v.lignes.count { it.marque != null }} / ${v.lignes.size} pointés"

    fun messageCloture(cas: Int) = if (cas == 0) "Appel clos." else "Appel clos : $cas cas ouvert(s) à traiter."

    fun messageValidation(r: ValidationAppelNuit) =
        if (r.nbEcarts == 0) "Appel validé : aucun écart." else "Appel validé (${r.urgence}) : ${r.nbEcarts} écart(s), ${r.casOuverts} cas ouvert(s)."
}

// ---------- Appels ----------

suspend fun ApiClient.appelsNuit(nuit: String): List<AppelNuit> =
    get(InternatAppel.cheminNuit(nuit), ListSerializer(AppelNuit.serializer()))

suspend fun ApiClient.vueAppelNuit(id: String): VueAppelNuit = get(InternatAppel.cheminVue(id), VueAppelNuit.serializer())

suspend fun ApiClient.ouvrirAppelNuit(corps: OuvertureAppelNuit, cle: String? = null): VueAppelNuit =
    post(InternatAppel.CHEMIN, json.encodeToString(OuvertureAppelNuit.serializer(), corps), VueAppelNuit.serializer(), cle = cle)

suspend fun ApiClient.pointerNuit(appel: String, corps: PointageNuit, cle: String? = null) {
    postSansReponse(InternatAppel.cheminPointages(appel), json.encodeToString(PointageNuit.serializer(), corps), cle)
}

suspend fun ApiClient.cloturerAppelNuit(id: String, cle: String? = null): ClotureAppelNuit =
    post(InternatAppel.cheminCloture(id), "{}", ClotureAppelNuit.serializer(), cle = cle)

suspend fun ApiClient.validerAppelNuit(id: String, cle: String? = null): ValidationAppelNuit =
    post(InternatAppel.cheminValidation(id), "{}", ValidationAppelNuit.serializer(), cle = cle)

/**
 * Envoie les pointages gardés, dans l'ordre des gestes. Un refus définitif du serveur retire le geste (il est compté) ; une
 * issue incertaine (réseau, serveur) arrête l'envoi et garde le reste.
 */
suspend fun ApiClient.envoyerPointagesNuit(journal: JournalAppelNuit, cles: ClesIntention): EnvoiPointages {
    var envoyes = 0
    var refuses = 0
    var motif: String? = null
    for (p in journal.enAttente()) {
        if (p !in journal.enAttente()) continue
        try {
            cles.executer("internat-pointage:${p.appel}:${p.eleve}:${p.marque}:${p.a}") { k ->
                pointerNuit(p.appel, PointageNuit(p.eleve, p.marque, p.a), k)
            }
            envoyes++
            journal.retirer(p)
        } catch (e: ErreurApi.NonAuthentifie) {
            throw e
        } catch (e: ErreurApi.HorsLigne) {
            break
        } catch (e: ErreurApi.Serveur) {
            break
        } catch (e: ErreurApi.DebitDepasse) {
            break
        } catch (e: ErreurApi.AppliTropAncienne) {
            throw e
        } catch (e: ErreurApi.Refus) {
            if (e.reessayerApresS != null) break // Même envoi « en cours » : on garde le geste.
            refuses++
            motif = e.message
            journal.retirer(p)
        } catch (e: ErreurApi) {
            refuses++
            motif = e.message
            journal.retirer(p)
        }
    }
    return EnvoiPointages(envoyes, refuses, journal.enAttente().size, motif)
}
