package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Surveillance d'examen, côté personnel (socle 38, lot EX16 mobile ; EXA-421) ----------
// Sources : `ent-db/src/examens_ex4.rs` (`MaSurveillance`), `ent-db/src/examens_ex6.rs` (`LigneAppel`, `IncidentVue`, `Emargement`,
// `Sortie`, `NouvelIncident`), `ent-api/src/examens_ex4.rs` et `examens_ex6.rs` (`GET /examens/mes-surveillances`,
// `GET /examens/salles/{id}/appel`, `POST /examens/candidats/{id}/emargement`, `POST /examens/candidats/{id}/sortie`,
// `POST /examens/epreuves/{id}/incidents`). Le surveillant voit sa salle, pointe les candidats, signale un incident ; le serveur
// juge (R-EX12) : il ne rend jamais le motif d'un aménagement, seulement les codes des mesures à appliquer.
// **Aucun cache hors ligne dans ce lot** : l'émargement partirait avec une clé d'idempotence, mais la file d'attente hors ligne de
// l'appel n'est pas branchée ici (voir la livraison).
// Erratum reçu en salle (EXA-422) : `ent-db/src/examens_errata.rs`, `GET /examens/mes-errata`, `POST /examens/errata/{id}/lu`. La gestion
// publie une correction du sujet ; le surveillant la lit dans sa salle et accuse réception (un seul accusé, rejouable sans effet).

@Serializable
data class MaSurveillance(
    val id: String,
    @SerialName("salle_epreuve_id") val salleEpreuveId: String,
    @SerialName("epreuve_id") val epreuveId: String,
    @SerialName("libelle_epreuve") val libelleEpreuve: String,
    val salle: String,
    val role: String,
    val debut: String,
    val fin: String,
    @SerialName("echange_demande") val echangeDemande: Boolean = false,
)

/** Une surveillance qu'un collègue propose de céder (`GET /examens/echanges`, EXA-152). */
@Serializable
data class EchangeOuvert(
    @SerialName("surveillance_id") val surveillanceId: String,
    val demandeur: String,
    @SerialName("libelle_epreuve") val libelleEpreuve: String,
    val salle: String,
    val role: String,
    val debut: String,
    val fin: String,
)

@Serializable
data class EchangeBody(val demander: Boolean)

@Serializable
data class LigneAppelExamen(
    @SerialName("candidat_id") val candidatId: String,
    @SerialName("eleve_id") val eleveId: String,
    val nom: String,
    val prenom: String,
    @SerialName("numero_table") val numeroTable: Int,
    val statut: String? = null,
    @SerialName("arrive_le") val arriveLe: String? = null,
    @SerialName("sortie_le") val sortieLe: String? = null,
    @SerialName("copie_rendue") val copieRendue: Boolean = false,
    val mesures: List<String> = emptyList(),
    @SerialName("retard_hors_delai") val retardHorsDelai: Boolean = false,
)

@Serializable
data class EmargementBody(
    val statut: String,
    val heure: String? = null,
    /** Rejeu d'un pointage pris sans réseau : heure du geste sur l'appareil. */
    @SerialName("saisi_appareil_le") val saisiAppareilLe: String? = null,
)

@Serializable
data class SortieBody(
    @SerialName("copie_rendue") val copieRendue: Boolean,
    val abandon: Boolean = false,
    val heure: String? = null,
    @SerialName("saisi_appareil_le") val saisiAppareilLe: String? = null,
)

/** Un geste d'émargement pas encore parti (`statut` : pointage ; `null` : sortie). `le` : heure de l'appareil. */
@Serializable
data class GesteExamen(
    val salle: String,
    val candidat: String,
    val statut: String? = null,
    val copie: Boolean = false,
    val abandon: Boolean = false,
    val le: String,
) {
    val sortie: Boolean get() = statut == null
}

/**
 * Journal local des gestes d'émargement non envoyés (logique pure). Un pointage et une sortie au plus par candidat ; le dernier
 * l'emporte sans changer de place, pour que le pointage parte avant la sortie. La persistance chiffrée est celle de l'application.
 */
class JournalExamen {
    private val json = Json { ignoreUnknownKeys = true }
    private var liste: List<GesteExamen> = emptyList()

    fun noter(g: GesteExamen) {
        // Absent : la sortie en attente n'a plus de sens.
        if (g.statut == "absent") liste = liste.filterNot { it.candidat == g.candidat && it.sortie }
        val i = liste.indexOfFirst { it.candidat == g.candidat && it.sortie == g.sortie }
        liste = if (i < 0) liste + g else liste.toMutableList().also { it[i] = g }
    }

    fun retirer(g: GesteExamen) {
        liste = liste.filterNot { it == g }
    }

    fun enAttente(): List<GesteExamen> = liste

    fun vider() {
        liste = emptyList()
    }

    fun exporter(): String = json.encodeToString(ListSerializer(GesteExamen.serializer()), liste)

    fun importer(texte: String) {
        liste = json.decodeFromString(ListSerializer(GesteExamen.serializer()), texte)
    }
}

@Serializable
data class CreeIncident(val id: String)

@Serializable
data class TempsCompenseBody(val minutes: Int, val motif: String)

@Serializable
data class IncidentBody(
    @SerialName("salle_epreuve_id") val salleEpreuveId: String? = null,
    val nature: String,
    val description: String,
)

/** Un erratum reçu en salle (`GET /examens/mes-errata`) : une correction du sujet, numérotée par épreuve. */
@Serializable
data class ErratumExamen(
    val id: String,
    @SerialName("epreuve_id") val epreuveId: String,
    @SerialName("libelle_epreuve") val libelleEpreuve: String,
    val numero: Int,
    val texte: String,
    @SerialName("publie_le") val publieLe: String,
    val lu: Boolean = false,
)

/** Ancien sujet de la banque de l'établissement (personnel seulement ; chaque téléchargement est journalisé). */
@Serializable
data class SujetBanque(
    @SerialName("sujet_id") val sujetId: String,
    val epreuve: String = "",
    val matiere: String? = null,
    val session: String = "",
    val variante: String = "",
)

@Serializable
data class LienSujet(val url: String)

data class EnvoiGestesExamen(val envoyes: Int, val refuses: Int, val restants: Int, val motif: String? = null)

/** Sous ce délai, le geste part « en direct » ; au-delà c'est un rejeu, que le serveur compare aux saisies faites depuis. */
private const val DIRECT_S = 60L

/** Envoie les gestes dans l'ordre. Sans réseau ils restent ; un refus définitif les retire et le dit. */
suspend fun ApiClient.envoyerGestesExamen(journal: JournalExamen, cles: ClesIntention, maintenant: () -> java.time.Instant = { java.time.Instant.now() }): EnvoiGestesExamen {
    var envoyes = 0
    var refuses = 0
    var motif: String? = null
    for (g in journal.enAttente()) {
        // Retiré entre-temps (session finie, autre geste) : il ne part pas.
        if (g !in journal.enAttente()) continue
        val rejeu = g.le.takeIf { runCatching { java.time.Duration.between(java.time.Instant.parse(it), maintenant()).seconds > DIRECT_S }.getOrDefault(false) }
        try {
            cles.executer("exa-geste:${g.candidat}:${g.statut ?: "sortie"}:${g.abandon}:${g.le}") { k ->
                if (g.sortie) {
                    val corps = SortieBody(g.copie, g.abandon, g.le, rejeu)
                    post("/examens/candidats/${ApiClient.seg(g.candidat)}/sortie", json.encodeToString(SortieBody.serializer(), corps), CorpsVide, cle = k)
                } else {
                    val corps = EmargementBody(g.statut!!, g.le, rejeu)
                    post("/examens/candidats/${ApiClient.seg(g.candidat)}/emargement", json.encodeToString(EmargementBody.serializer(), corps), CorpsVide, cle = k)
                }
            }
            envoyes++
            journal.retirer(g)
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
            if (e.reessayerApresS != null) break
            refuses++
            motif = e.message
            journal.retirer(g)
        } catch (e: ErreurApi) {
            refuses++
            motif = e.message
            journal.retirer(g)
        }
    }
    return EnvoiGestesExamen(envoyes, refuses, journal.enAttente().size, motif)
}

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object SurveillanceExamens {
    const val DESCRIPTION_MAX = 600

    /** Ce que l'appel montre : la lecture du serveur, puis les gestes encore sur le téléphone. */
    fun appliquer(lignes: List<LigneAppelExamen>, gestes: List<GesteExamen>): List<LigneAppelExamen> = lignes.map { l ->
        gestes.filter { it.candidat == l.candidatId }.fold(l) { a, g ->
            when {
                !g.sortie -> a.copy(statut = g.statut, sortieLe = if (g.statut == "absent") null else a.sortieLe)
                else -> a.copy(sortieLe = g.le, copieRendue = g.copie, statut = if (g.abandon) "abandon" else a.statut)
            }
        }
    }

    val STATUTS: List<Pair<String, String>> = listOf("present" to "Présent", "retard" to "En retard", "absent" to "Absent")

    val NATURES_INCIDENT: List<Pair<String, String>> = listOf(
        "malaise" to "Malaise",
        "sortie" to "Sortie",
        "materiel" to "Matériel",
        "sujet_errone" to "Sujet erroné",
        "alerte" to "Alerte",
        "autre" to "Autre",
    )

    fun libelleStatut(code: String?) = when (code) {
        null -> "Pas encore pointé"
        else -> STATUTS.firstOrNull { it.first == code }?.second ?: "Inconnu"
    }

    fun libelleRole(code: String) = when (code) {
        "surveillant" -> "Surveillant"
        "secretaire" -> "Secrétaire"
        "lecteur" -> "Lecteur"
        "appariteur" -> "Appariteur"
        else -> code
    }

    /** Libellé d'une mesure à appliquer (code du catalogue d'accompagnement), jamais son motif. */
    fun libelleMesure(code: String) = when (code) {
        "tiers_temps" -> "Tiers-temps"
        "salle_separee" -> "Salle séparée"
        "ordinateur" -> "Ordinateur"
        "secretaire" -> "Secrétaire"
        "lecteur" -> "Lecteur"
        "agrandi" -> "Sujet agrandi"
        else -> code.replace('_', ' ').replaceFirstChar { it.uppercase() }
    }

    private val FORMAT: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm").withZone(ZoneId.of("Europe/Paris"))

    fun dateHeure(iso: String): String = runCatching { FORMAT.format(Instant.parse(iso)) }.getOrDefault(iso)

    fun titre(s: MaSurveillance) = "${s.libelleEpreuve} · salle ${s.salle}"

    fun detail(s: MaSurveillance) = "${libelleRole(s.role)} · ${dateHeure(s.debut)} à ${dateHeure(s.fin).substringAfter("à ")}"

    fun titreEchange(e: EchangeOuvert) = "${e.libelleEpreuve} · salle ${e.salle}"

    fun detailEchange(e: EchangeOuvert) = "${libelleRole(e.role)} · ${dateHeure(e.debut)} à ${dateHeure(e.fin).substringAfter("à ")} · proposée par ${e.demandeur}"

    fun intentionEchange(surveillance: String, demander: Boolean) = "exa-echange:$surveillance:$demander"
    fun intentionReprise(surveillance: String) = "exa-reprise:$surveillance"

    /** Les prochaines surveillances d'abord. */
    fun ordonner(l: List<MaSurveillance>) = l.sortedBy { it.debut }

    /** L'appel dans l'ordre des tables. */
    fun ordonnerAppel(l: List<LigneAppelExamen>) = l.sortedBy { it.numeroTable }

    fun nomComplet(c: LigneAppelExamen) = "${c.prenom} ${c.nom}"

    /** Résumé de l'appel : « 18 présents sur 24, 2 absents, 4 à pointer ». */
    fun resume(l: List<LigneAppelExamen>): String {
        val presents = l.count { it.statut == "present" || it.statut == "retard" }
        val absents = l.count { it.statut == "absent" }
        val restants = l.count { it.statut == null }
        return "$presents présent(s) sur ${l.size}, $absents absent(s), $restants à pointer"
    }

    /** Un candidat présent et pas encore sorti peut quitter la salle ; un absent ou un non pointé, non. */
    fun peutSortir(c: LigneAppelExamen) = (c.statut == "present" || c.statut == "retard") && c.sortieLe == null

    /** Errata d'une épreuve, les non lus d'abord, puis du plus récent au plus ancien. */
    fun erratasEpreuve(l: List<ErratumExamen>, epreuveId: String): List<ErratumExamen> =
        l.filter { it.epreuveId == epreuveId }.sortedWith(compareBy<ErratumExamen> { it.lu }.thenByDescending { it.numero })

    fun nbNonLus(l: List<ErratumExamen>, epreuveId: String? = null) = l.count { !it.lu && (epreuveId == null || it.epreuveId == epreuveId) }

    /** « 2 errata à lire » ; vide s'il n'y en a pas (rien à afficher). */
    fun libelleNonLus(n: Int) = when (n) {
        0 -> ""
        1 -> "1 erratum à lire"
        else -> "$n errata à lire"
    }

    fun titreErratum(e: ErratumExamen) = "Erratum n° ${e.numero} · ${e.libelleEpreuve}"

    fun erreurIncident(description: String): String? = when {
        description.trim().isEmpty() -> "Décris ce qui s'est passé."
        description.trim().length > DESCRIPTION_MAX -> "La description est trop longue."
        else -> null
    }

    fun corpsIncident(salleEpreuveId: String?, nature: String, description: String) = IncidentBody(salleEpreuveId, nature, description.trim())

    /** Clés d'idempotence : le même geste rejoué après une coupure ne crée pas de doublon. */
    fun intentionEmargement(candidat: String, statut: String) = "exa-emargement:$candidat:$statut"
    fun intentionSortie(candidat: String, abandon: Boolean) = "exa-sortie:$candidat:$abandon"
    fun intentionIncident(c: IncidentBody) = "exa-incident:${c.salleEpreuveId ?: ""}:${c.nature}:${c.description}"
    fun intentionErratumLu(erratumId: String) = "exa-erratum-lu:$erratumId"
    fun intentionTemps(salle: String, corps: TempsCompenseBody) = "exa-temps:$salle:${corps.minutes}:${corps.motif}"

    /** Nul tant que la saisie n'est pas envoyable. */
    fun corpsTemps(minutes: String, motif: String): TempsCompenseBody? {
        val m = minutes.trim().toIntOrNull() ?: return null
        val t = motif.trim()
        return if (m in 1..120 && t.isNotEmpty() && t.length <= 400) TempsCompenseBody(m, t) else null
    }
}

// ---------- Appels ----------

suspend fun ApiClient.banqueSujetsExamens(): List<SujetBanque> =
    get("/examens/banque-sujets", ListSerializer(SujetBanque.serializer()))

suspend fun ApiClient.lienSujetBanque(sujetId: String, cle: String): LienSujet =
    post("/examens/banque-sujets/${ApiClient.seg(sujetId)}/lien", "{}", LienSujet.serializer(), cle = cle)

suspend fun ApiClient.mesSurveillancesExamen(): List<MaSurveillance> =
    get("/examens/mes-surveillances", ListSerializer(MaSurveillance.serializer()))

suspend fun ApiClient.appelSalleExamen(salleEpreuveId: String): List<LigneAppelExamen> =
    get("/examens/salles/${ApiClient.seg(salleEpreuveId)}/appel", ListSerializer(LigneAppelExamen.serializer()))

suspend fun ApiClient.emargerCandidat(candidatId: String, statut: String, cle: String? = null) {
    post("/examens/candidats/${ApiClient.seg(candidatId)}/emargement", json.encodeToString(EmargementBody.serializer(), EmargementBody(statut)), CorpsVide, cle = cle)
}

suspend fun ApiClient.sortieCandidat(candidatId: String, copieRendue: Boolean, abandon: Boolean, cle: String? = null) {
    post("/examens/candidats/${ApiClient.seg(candidatId)}/sortie", json.encodeToString(SortieBody.serializer(), SortieBody(copieRendue, abandon)), CorpsVide, cle = cle)
}

suspend fun ApiClient.signalerIncidentExamen(epreuveId: String, corps: IncidentBody, cle: String? = null): CreeIncident =
    post("/examens/epreuves/${ApiClient.seg(epreuveId)}/incidents", json.encodeToString(IncidentBody.serializer(), corps), CreeIncident.serializer(), cle = cle)

suspend fun ApiClient.rendreTempsExamen(salleEpreuveId: String, corps: TempsCompenseBody, cle: String? = null) {
    post("/examens/salles/${ApiClient.seg(salleEpreuveId)}/temps-compense", json.encodeToString(TempsCompenseBody.serializer(), corps), CorpsVide, cle = cle)
}

suspend fun ApiClient.erratasExamen(): List<ErratumExamen> =
    get("/examens/mes-errata", ListSerializer(ErratumExamen.serializer()))

suspend fun ApiClient.accuserErratum(erratumId: String, cle: String? = null) {
    post("/examens/errata/${ApiClient.seg(erratumId)}/lu", "{}", CorpsVide, cle = cle)
}

suspend fun ApiClient.echangesSurveillance(): List<EchangeOuvert> =
    get("/examens/echanges", ListSerializer(EchangeOuvert.serializer()))

suspend fun ApiClient.demanderEchange(surveillanceId: String, demander: Boolean, cle: String? = null) {
    post("/examens/surveillances/${ApiClient.seg(surveillanceId)}/echange", json.encodeToString(EchangeBody.serializer(), EchangeBody(demander)), CorpsVide, cle = cle)
}

suspend fun ApiClient.reprendreSurveillance(surveillanceId: String, cle: String? = null) {
    post("/examens/surveillances/${ApiClient.seg(surveillanceId)}/reprise", "{}", CorpsVide, cle = cle)
}

// ---------- Module (registre) ----------

/** « Surveillance d'examen » (socle 38, EX16) : le surveillant voit sa salle, pointe les candidats et signale un incident. */
val MODULE_SURVEILLANCE_EXAMEN = Module("SURVEILLANCE_EXAMEN", "Surveillance d'examen", 234, "surveillance")

val DECLARATION_SURVEILLANCE_EXAMEN = declarer(MODULE_SURVEILLANCE_EXAMEN) {
    it.profil == Profil.PERSONNEL && (it.enseigne || it.a("examens.session_gerer"))
}
