package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.nullable
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Instances et vie démocratique (socle 46, lots DEM0 et DEM1), lecture seule ----------
// Sources : `ent-api/src/instances_dem0.rs` (routes `/instances*` et `/mandats/mes`). Le personnel qui lit les notes (droit
// `instances.lire`) voit les instances de l'année, leur composition à une date (jamais de coordonnées : nom et prénom) et ses
// propres mandats. Le serveur juge tout ; créations, mandats, scrutins et saisies restent sur le web (D-003).

/** `GET /instances/annee-courante` : l'année scolaire courante (point d'entrée), ou rien si aucune année n'est ouverte. */
@Serializable
data class AnneeCouranteMobile(
    @SerialName("annee_id") val anneeId: String,
    val libelle: String,
)

/** `GET /instances` : une instance de l'année. */
@Serializable
data class InstanceMobile(
    val id: String,
    @SerialName("type_code") val typeCode: String? = null,
    val libelle: String,
    val du: String,
    val au: String? = null,
    val etat: String,
)

/** `GET /instances/{id}/composition` : seuls les indicateurs utiles à la lecture sont décodés ; les sièges restent sur le web. */
@Serializable
data class CompositionMobile(
    val instance: InstanceMobile,
    val date: String,
    @SerialName("en_exercice_deliberatif") val enExerciceDeliberatif: Int,
    val vacants: Int,
    val complete: Boolean,
)

/** `GET /mandats/mes` : un mandat de la personne connectée. */
@Serializable
data class MandatMobile(
    val id: String,
    @SerialName("instance_id") val instanceId: String,
    @SerialName("instance_libelle") val instanceLibelle: String,
    @SerialName("college_code") val collegeCode: String? = null,
    /** `titulaire` ou `suppleant`. */
    val qualite: String,
    val fondement: String,
    val du: String,
    @SerialName("au_prevu") val auPrevu: String? = null,
    @SerialName("clos_le") val closLe: String? = null,
)

/** Libellés et règles d'affichage (identiques au web, `ent-web-api/src/instances.rs`). */
object Instances {
    val MODULE = Module("INSTANCES", "Instances", 147, "liste")

    /** Visible du personnel qui lit les instances ; le serveur reste seul juge. */
    val DECLARATION: DeclarationModule = declarer(MODULE) { c ->
        c.profil == Profil.PERSONNEL && c.aEtablissement("instances.lire")
    }

    val MODULE_MES = Module("MES_INSTANCES", "Mes instances", 98, "liste")

    /** Familles et élèves : leurs élections et leurs séances (le personnel les trouve dans « Instances »). */
    val DECLARATION_MES: DeclarationModule = declarer(MODULE_MES) { c -> c.profil != Profil.PERSONNEL }

    fun libelleEtatElection(e: String) = when (e) {
        "liste_figee" -> "Candidatures ouvertes"
        "candidatures_arretees" -> "Vote en cours"
        "close", "saisie", "ecart", "departage_requis" -> "Dépouillement"
        "calculee" -> "Résultats à proclamer"
        "proclamee" -> "Résultats proclamés"
        else -> "État à préciser"
    }

    fun titrePv(etat: String) = if (etat == "approuve") "Procès-verbal" else "Projet de procès-verbal"

    fun libellePoint(p: PointMobile) = when (p.vote?.adopte) {
        true -> "${p.intitule} : adopté"
        false -> "${p.intitule} : rejeté"
        null -> p.intitule
    }

    fun libelleQualite(q: String) = when (q) {
        "titulaire" -> "Titulaire"
        "suppleant" -> "Suppléant"
        else -> "Qualité à préciser"
    }

    fun libelleFondement(f: String) = when (f) {
        "election" -> "Élu"
        "designation" -> "Désigné"
        "de_droit" -> "De droit"
        "tirage_au_sort" -> "Tiré au sort"
        else -> "Fondement à préciser"
    }

    fun libelleComposition(c: CompositionMobile): String =
        if (c.complete) "Composition complète" else "Composition incomplète : ${c.vacants} siège(s) vacant(s)"

    fun libelleMandat(m: MandatMobile): String {
        val fin = m.closLe?.let { "clos le $it" } ?: m.auPrevu?.let { "jusqu'au $it" } ?: "sans fin prévue"
        return "${libelleQualite(m.qualite)} · ${libelleFondement(m.fondement)} · depuis le ${m.du}, $fin"
    }
}

// ---------- Élections et séances (lots DEM2 à DEM6), lecture seule pour les électeurs et les élus ----------

@Serializable
data class ElectionMobile(
    val id: String,
    val libelle: String,
    @SerialName("date_scrutin") val dateScrutin: String,
    val etat: String,
)

@Serializable
data class CandidatMobile(val nom: String)

@Serializable
data class ListeMobile(val libelle: String, val candidats: List<CandidatMobile> = emptyList())

@Serializable
data class EluMobile(val nom: String)

/** `GET /mes-instances/elections` : les élections où la personne est électrice. */
@Serializable
data class MonElectionMobile(
    val election: ElectionMobile,
    val listes: List<ListeMobile> = emptyList(),
    val elus: List<EluMobile> = emptyList(),
    /** Une candidature à mon nom attend mon accord. */
    @SerialName("accord_attendu") val accordAttendu: Boolean = false,
)

/** `GET /mes-instances/scrutins` : l'élection des délégués de ma classe. */
@Serializable
data class MonScrutinMobile(
    val id: String,
    val classe: String,
    @SerialName("date_scrutin") val dateScrutin: String,
    val etat: String,
    @SerialName("professeur_principal") val professeurPrincipal: Boolean = false,
    val candidat: Boolean = false,
) {
    /** Un élève peut se porter candidat tant que les candidatures sont ouvertes. */
    val candidatureOuverte: Boolean get() = etat == "ouvert" && !candidat && !professeurPrincipal
}

@Serializable
data class SeanceMobile(
    val id: String,
    @SerialName("instance_libelle") val instanceLibelle: String,
    val numero: Int,
    @SerialName("date_seance") val dateSeance: String,
    val heure: String,
    val lieu: String? = null,
    val etat: String,
    @SerialName("pv_etat") val pvEtat: String = "absent",
)

@Serializable
data class VoteMobile(val adopte: Boolean)

@Serializable
data class PointMobile(val intitule: String, val vote: VoteMobile? = null)

/** `GET /mes-instances/seances` : les séances des instances où la personne siège. */
@Serializable
data class MaSeanceMobile(
    val seance: SeanceMobile,
    val points: List<PointMobile> = emptyList(),
    val pieces: List<PieceSeanceMobile> = emptyList(),
    /** Projet diffusé aux membres, ou procès-verbal approuvé. */
    @SerialName("pv_texte") val pvTexte: String? = null,
)

/** Un document du dossier de séance ; le serveur retire ce qu'un élève ne doit pas voir. */
@Serializable
data class PieceSeanceMobile(val id: String, val intitule: String, val mime: String? = null)

@Serializable
private data class LienPieceSeance(val url: String)

/** Octets d'un document de séance : un lien court, suivi aussitôt. */
suspend fun ApiClient.octetsPieceSeance(id: String): ByteArray =
    octetsSignes(postSansCorps("/seances/pieces/${ApiClient.seg(id)}/lien", LienPieceSeance.serializer()).url)

// ---------- Appels (lecture seule) ----------

suspend fun ApiClient.anneeCouranteInstances(): AnneeCouranteMobile? =
    get("/instances/annee-courante", AnneeCouranteMobile.serializer().nullable)

suspend fun ApiClient.instancesDeLAnnee(annee: String): List<InstanceMobile> =
    get("/instances?annee=${ApiClient.q(annee)}", ListSerializer(InstanceMobile.serializer()))

suspend fun ApiClient.compositionInstance(instance: String, date: String): CompositionMobile =
    get("/instances/${ApiClient.q(instance)}/composition?date=${ApiClient.q(date)}", CompositionMobile.serializer())

suspend fun ApiClient.mesMandatsInstances(): List<MandatMobile> =
    get("/mandats/mes", ListSerializer(MandatMobile.serializer()))

suspend fun ApiClient.mesElections(): List<MonElectionMobile> =
    get("/mes-instances/elections", ListSerializer(MonElectionMobile.serializer()))

suspend fun ApiClient.accepterCandidature(election: String) {
    postSansReponse("/elections-ca/${ApiClient.seg(election)}/accord")
}

suspend fun ApiClient.mesScrutins(): List<MonScrutinMobile> =
    get("/mes-instances/scrutins", ListSerializer(MonScrutinMobile.serializer()))

suspend fun ApiClient.meporterCandidat(scrutin: String) {
    postSansReponse("/mes-instances/scrutins/${ApiClient.seg(scrutin)}/candidature")
}

suspend fun ApiClient.mesSeances(): List<MaSeanceMobile> =
    get("/mes-instances/seances", ListSerializer(MaSeanceMobile.serializer()))

// Annuaire des élus, accords aux associations de parents et projets des élèves (CVL, CVC). La gestion (associations,
// conservation, avis, réponses) et le dépôt d'un projet restent sur le web.
@Serializable
data class EluAnnuaireMobile(
    @SerialName("instance_libelle") val instanceLibelle: String,
    @SerialName("college_libelle") val collegeLibelle: String? = null,
    val qualite: String,
    val nom: String,
    val classe: String? = null,
)

@Serializable
data class AssociationMobile(val nom: String, @SerialName("contact_public") val contactPublic: String? = null)

@Serializable
data class AnnuaireElusMobile(val elus: List<EluAnnuaireMobile> = emptyList(), val associations: List<AssociationMobile> = emptyList())

@Serializable
data class AccordAssoMobile(@SerialName("association_id") val associationId: String, val nom: String, val accorde: Boolean)

@Serializable
data class MesAccordsMobile(val concerne: Boolean, val accords: List<AccordAssoMobile> = emptyList())

@Serializable
data class ProjetElevesMobile(
    val id: String,
    @SerialName("instance_libelle") val instanceLibelle: String,
    val titre: String,
    val etat: String,
    val reponse: String? = null,
)

@Serializable
data class MesProjetsMobile(val projets: List<ProjetElevesMobile> = emptyList())

suspend fun ApiClient.annuaireElus(): AnnuaireElusMobile = get("/elus/annuaire", AnnuaireElusMobile.serializer())

suspend fun ApiClient.mesAccordsAssociations(): MesAccordsMobile = get("/elus/mes-accords", MesAccordsMobile.serializer())

suspend fun ApiClient.poserAccordAssociation(id: String, accorde: Boolean) =
    postSansReponse("/elus/mes-accords/${ApiClient.seg(id)}", """{"accorde":$accorde}""")

suspend fun ApiClient.mesProjetsEleves(): MesProjetsMobile = get("/mes-projets-eleves", MesProjetsMobile.serializer())

// Représentants des parents (DEM7) et vote de séance (DEM11, éteint par défaut : `actif` est faux tant que la plateforme ne
// l'allume pas). Publier, désigner les représentants et ouvrir ou clore un vote restent sur le web.
@Serializable
data class DestinationRepMobile(
    @SerialName("classe_id") val classeId: String? = null,
    val libelle: String,
    val representants: List<String> = emptyList(),
)

@Serializable
data class MessageRepMobile(val auteur: String, @SerialName("de_moi") val deMoi: Boolean, val texte: String)

@Serializable
data class FilRepMobile(
    val id: String,
    val sujet: String,
    val destinataire: String,
    val recu: Boolean,
    val messages: List<MessageRepMobile> = emptyList(),
)

@Serializable
data class PublicationRepMobile(val id: String, val destinataire: String, val auteur: String, val titre: String, val texte: String)

@Serializable
data class EspaceRepMobile(
    val destinations: List<DestinationRepMobile> = emptyList(),
    val fils: List<FilRepMobile> = emptyList(),
    val publications: List<PublicationRepMobile> = emptyList(),
)

@Serializable
data class ScrutinSeanceMobile(
    val id: String,
    val intitule: String,
    @SerialName("instance_libelle") val instanceLibelle: String,
    val secret: Boolean,
    val votants: Int,
    val attendus: Int,
    @SerialName("mes_voix") val mesVoix: Int,
)

@Serializable
data class VoteSeanceMobile(val actif: Boolean, val scrutins: List<ScrutinSeanceMobile> = emptyList())

/** Limite du vote secret, dite à l'écran (même phrase que le web). */
const val LIMITE_VOTE_SECRET = "Vote secret : aucun écran ni aucun bulletin ne porte votre nom, mais un administrateur de la base de données pourrait rapprocher qui a voté quoi."

/** Choix proposés sur un bulletin de séance : code envoyé et libellé affiché. */
val CHOIX_VOTE_SEANCE = listOf("pour" to "Pour", "contre" to "Contre", "abstention" to "Abstention", "refus" to "Ne prend pas part au vote")

suspend fun ApiClient.espaceRepresentants(): EspaceRepMobile = get("/representants", EspaceRepMobile.serializer())

suspend fun ApiClient.ecrireAuxRepresentants(classeId: String?, sujet: String, texte: String) =
    postSansReponse(
        "/representants/fils",
        buildJsonObject { put("classe_id", classeId); put("sujet", sujet); put("texte", texte) }.toString(),
    )

suspend fun ApiClient.repondreAuFil(fil: String, texte: String) =
    postSansReponse("/representants/fils/${ApiClient.seg(fil)}/reponses", buildJsonObject { put("texte", texte) }.toString())

suspend fun ApiClient.mesVotesSeance(): VoteSeanceMobile = get("/vote-seance/mes-votes", VoteSeanceMobile.serializer())

suspend fun ApiClient.voterEnSeance(scrutin: String, choix: String) =
    postSansReponse("/vote-seance/scrutins/${ApiClient.seg(scrutin)}/voix", buildJsonObject { put("choix", choix) }.toString())
