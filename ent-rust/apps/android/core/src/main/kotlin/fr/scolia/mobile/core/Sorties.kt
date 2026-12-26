package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

// ---------- Sorties et voyages, côté famille et élève (socle 42 : voyages) ----------
// Sources : `ent-db/src/voyages_repo.rs` (`VoyageFamille`, `VoyageFamilleDetail`), `GET /voyages/famille` et `GET /voyages/famille/{id}` : les sorties ouvertes, prêtes, en cours
// ou rentrées où un enfant du compte est inscrit (les propositions, désistements et retraits ne sont pas rendus).
// **Lecture seule** : l'inscription, les autorisations signées et les paiements se font sur le web (D-003). Le serveur
// juge qui peut lire. Aucune lecture ne passe par le cache hors ligne.

/** Une sortie vue par la famille : une ligne par enfant inscrit. */
@Serializable
data class SortieFamille(
    @SerialName("sortie_id") val sortieId: String,
    val titre: String,
    /** Instants UTC (ISO 8601). */
    val debut: String,
    val fin: String,
    val destination: String = "proximite",
    @SerialName("destination_libelle") val destinationLibelle: String? = null,
    @SerialName("point_rendez_vous") val pointRendezVous: String? = null,
    val etat: String,
    @SerialName("enfant_prenom") val enfantPrenom: String,
    @SerialName("etat_participant") val etatParticipant: String,
)

/** Une étape du programme (type : depart, depot, reprise, visite, hebergement, retour, reunion, autre). */
@Serializable
data class EtapeSortie(
    val type: String,
    val debut: String,
    val fin: String? = null,
    val lieu: String? = null,
)

/**
 * Détail d'une sortie pour la famille (`GET /voyages/famille/{id}`) : jamais la liste des participants, les coordonnées
 * des accompagnateurs ni les données d'autres élèves.
 */
@Serializable
data class DetailSortieFamille(
    @SerialName("sortie_id") val sortieId: String,
    val titre: String,
    val objectifs: String? = null,
    val nature: String = "facultative",
    val forme: String = "sans_nuitee",
    val destination: String = "proximite",
    val pays: String? = null,
    @SerialName("destination_libelle") val destinationLibelle: String? = null,
    @SerialName("programme_libelle") val programmeLibelle: String? = null,
    val debut: String,
    val fin: String,
    @SerialName("point_rendez_vous") val pointRendezVous: String? = null,
    @SerialName("consignes_transport") val consignesTransport: String? = null,
    val etat: String,
    /** Dernier jour d'inscription (date ISO). */
    @SerialName("inscription_limite") val inscriptionLimite: String? = null,
    @SerialName("paiement_modalites") val paiementModalites: String? = null,
    @SerialName("prix_centimes") val prixCentimes: Long? = null,
    @SerialName("cheques_vacances") val chequesVacances: Boolean = false,
    @SerialName("places_restantes") val placesRestantes: Long? = null,
    @SerialName("documents_demandes") val documentsDemandes: List<String> = emptyList(),
    val etapes: List<EtapeSortie> = emptyList(),
)

/** Logique d'écran pure (testée hors Android). Aucune règle métier : le serveur décide. */
object Sorties {
    const val PREFIXE_CHEMINS = "/voyages/"

    const val MENTION_WEB = "L'inscription et les paiements se font sur le web ; les autorisations se signent dans « Sorties : autorisations »."

    private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
    private val FORMAT_JOUR: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy").withZone(PARIS)
    private val FORMAT_HEURE: DateTimeFormatter = DateTimeFormatter.ofPattern("HH:mm").withZone(PARIS)

    private fun instant(iso: String): Instant? = runCatching { Instant.parse(iso) }.getOrNull()

    /** « 18/06/2026 à 08:30 » (heure de Paris) ; la chaîne d'origine si elle est illisible. */
    fun dateHeure(iso: String): String {
        val i = instant(iso) ?: return iso
        return "${FORMAT_JOUR.format(i)} à ${FORMAT_HEURE.format(i)}"
    }

    /** Une journée : « 18/06/2026 de 08:30 à 17:00 » ; sinon « Du 18/06/2026 à 08:00 au 20/06/2026 à 18:00 ». */
    fun periode(debut: String, fin: String): String {
        val d = instant(debut)
        val f = instant(fin)
        if (d == null || f == null) return "${dateHeure(debut)} → ${dateHeure(fin)}"
        return if (FORMAT_JOUR.format(d) == FORMAT_JOUR.format(f)) {
            "${FORMAT_JOUR.format(d)} de ${FORMAT_HEURE.format(d)} à ${FORMAT_HEURE.format(f)}"
        } else {
            "Du ${dateHeure(debut)} au ${dateHeure(fin)}"
        }
    }

    /** `2026-06-05` → `05/06/2026`. */
    fun date(iso: String): String {
        val d = iso.take(10).split('-')
        return if (d.size == 3) "${d[2]}/${d[1]}/${d[0]}" else iso
    }

    fun libelleDestination(d: String) = when (d) {
        "proximite" -> "Sortie de proximité"
        "france" -> "En France"
        "frontalier" -> "Pays frontalier"
        "etranger" -> "À l'étranger"
        else -> d
    }

    fun libelleEtatSortie(e: String) = when (e) {
        "ouverte" -> "Inscriptions ouvertes"
        "prete" -> "Prête au départ"
        "en_cours" -> "En cours"
        "rentree" -> "Rentrée"
        else -> e
    }

    fun libelleParticipant(e: String) = when (e) {
        "propose" -> "Proposé : inscription à confirmer"
        "inscrit" -> "Inscrit"
        "liste_attente" -> "Sur liste d'attente"
        "pret" -> "Prêt pour le départ"
        "bloque" -> "Dossier à compléter"
        "parti" -> "Parti"
        "absent_depart" -> "Absent au départ"
        "rentre" -> "Rentré"
        "remis" -> "Remis à la famille"
        "parti_seul_autorise" -> "Rentre seul (autorisé)"
        "exclu_disciplinaire" -> "Exclu de la sortie"
        else -> e
    }

    /** « 45,00 € » (centimes) ; « Prix non annoncé » sans prix. */
    fun prix(centimes: Long?): String {
        if (centimes == null) return "Prix non annoncé"
        val euros = centimes / 100
        val reste = (centimes % 100).toInt()
        return "$euros,${"%02d".format(reste)} €"
    }

    fun libelleDocument(code: String) = when (code) {
        "autorisation_participation" -> "Autorisation de participation"
        "autorisation_soins" -> "Autorisation de soins"
        "droit_image" -> "Droit à l'image"
        else -> code
    }

    fun libelleEtape(t: String) = when (t) {
        "depart" -> "Départ"
        "depot" -> "Dépose"
        "reprise" -> "Reprise"
        "visite" -> "Visite"
        "hebergement" -> "Hébergement"
        "retour" -> "Retour"
        "reunion" -> "Réunion"
        else -> "Étape"
    }

    fun ligneEtape(e: EtapeSortie): String {
        val lieu = e.lieu?.trim()?.takeIf { it.isNotEmpty() }?.let { " · $it" }.orEmpty()
        return "${dateHeure(e.debut)} · ${libelleEtape(e.type)}$lieu"
    }

    fun placesRestantes(n: Long?): String? = when {
        n == null -> null
        n <= 0 -> "Complet"
        n == 1L -> "1 place restante"
        else -> "$n places restantes"
    }

    /** Lignes du détail, dans l'ordre d'affichage (les parties absentes sont omises). */
    fun lignesDetail(d: DetailSortieFamille): List<String> = buildList {
        add(periode(d.debut, d.fin))
        val lieu = d.destinationLibelle?.trim()?.takeIf { it.isNotEmpty() } ?: libelleDestination(d.destination)
        add(lieu + d.pays?.trim()?.takeIf { it.isNotEmpty() }?.let { " ($it)" }.orEmpty())
        add(if (d.nature == "obligatoire") "Sortie obligatoire" else "Sortie facultative")
        d.objectifs?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Objectifs : $it") }
        d.programmeLibelle?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Programme : $it") }
        d.pointRendezVous?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Rendez-vous : $it") }
        d.consignesTransport?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Transport : $it") }
        add("Coût : ${prix(d.prixCentimes)}" + if (d.chequesVacances) " (chèques-vacances acceptés)" else "")
        d.paiementModalites?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Paiement : $it") }
        d.inscriptionLimite?.let { add("Inscriptions jusqu'au ${date(it)}") }
        placesRestantes(d.placesRestantes)?.let { add(it) }
        if (d.documentsDemandes.isNotEmpty()) add("Documents demandés : " + d.documentsDemandes.joinToString(", ") { libelleDocument(it) })
    }

    /** Par date de départ, puis par prénom (ordre stable à égalité). */
    fun ordonner(l: List<SortieFamille>): List<SortieFamille> =
        l.sortedWith(compareBy<SortieFamille> { instant(it.debut) ?: Instant.EPOCH }.thenBy { it.enfantPrenom })

    /** Titre de la ligne : « Titre — Prénom ». */
    fun titre(s: SortieFamille) = "${s.titre} — ${s.enfantPrenom}"

    /** Période, destination et état de la sortie, en une ligne. */
    fun detail(s: SortieFamille): String {
        val lieu = s.destinationLibelle?.trim()?.takeIf { it.isNotEmpty() } ?: libelleDestination(s.destination)
        return "${periode(s.debut, s.fin)} · $lieu · ${libelleEtatSortie(s.etat)}"
    }

    /** Rendez-vous et situation de l'enfant, en lignes courtes. */
    fun complements(s: SortieFamille): List<String> = buildList {
        s.pointRendezVous?.trim()?.takeIf { it.isNotEmpty() }?.let { add("Rendez-vous : $it") }
        if (s.destination != "proximite") add(libelleDestination(s.destination))
        add("${s.enfantPrenom} : ${libelleParticipant(s.etatParticipant)}")
    }
}

// ---------- Appels ----------

/** `GET /voyages/famille` : les sorties des enfants du compte (ou de l'élève lui-même). */
suspend fun ApiClient.sortiesFamille(): List<SortieFamille> =
    get("/voyages/famille", ListSerializer(SortieFamille.serializer()))

/** `GET /voyages/famille/{id}` : le détail limité aux champs famille ; « introuvable » hors lien parent-enfant. */
suspend fun ApiClient.detailSortieFamille(sortieId: String): DetailSortieFamille =
    get("/voyages/famille/${ApiClient.seg(sortieId)}", DetailSortieFamille.serializer())

// ---------- Module (registre) ----------

/** Sorties et voyages (socle 42) : sorties où l'enfant est inscrit ; lecture, pour les élèves et les familles. */
val MODULE_SORTIES = Module("SORTIES", "Sorties et voyages", 202, "calendrier")

val DECLARATION_SORTIES = declarer(MODULE_SORTIES) { it.profil == Profil.FAMILLE || it.profil == Profil.ELEVE }
