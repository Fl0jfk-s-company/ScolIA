package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// ---------- Espaces de travail des personnels (socle 32) ----------
// Sources : `ent-db/src/espaces.rs`, `ent-api/src/espaces.rs`. Le mobile couvre le quotidien : parcourir, ouvrir ou
// enregistrer un fichier, en envoyer un, créer un dossier, partager avec un collègue, revenir à une version, mettre à
// la corbeille et restaurer, gérer les membres. Vider la corbeille et renommer restent sur le web. Le serveur reste
// juge ; les fichiers ne sont jamais mis en cache hors ligne.

@Serializable
data class EspaceTravail(
    val id: String,
    @SerialName("type_espace") val typeEspace: String = "",
    val libelle: String,
    val role: String = "lecteur",
    @SerialName("nb_membres") val nbMembres: Long = 0,
    @SerialName("octets_utilises") val octetsUtilises: Long = 0,
)

@Serializable
data class DossierEspace(val id: String, val nom: String, @SerialName("nb_elements") val nbElements: Long = 0)

@Serializable
data class FichierEspace(
    val id: String,
    val nom: String,
    /** `analyse` tant que l'antivirus n'a pas rendu son verdict. */
    val etat: String = "",
    @SerialName("auteur_nom") val auteurNom: String = "",
    val taille: Long? = null,
    /** `fichier`, `lien` ou `page`. */
    val nature: String = "fichier",
) {
    /** Un lien ou une page : rien à enregistrer, on l'ouvre. */
    val estNote: Boolean get() = nature == "lien" || nature == "page"
}

/** Contenu d'un lien ou d'une page (texte simple). */
@Serializable
data class NoteEspace(val id: String, val nature: String, val nom: String, val url: String? = null, val texte: String? = null)

@Serializable
data class ContenuEspace(
    @SerialName("espace_id") val espaceId: String,
    val chemin: List<DossierEspace> = emptyList(),
    val dossiers: List<DossierEspace> = emptyList(),
    val elements: List<FichierEspace> = emptyList(),
    @SerialName("peut_ecrire") val peutEcrire: Boolean = false,
    val role: String? = null,
)

@Serializable
data class CollegueEspace(
    @SerialName("personne_id") val personneId: String,
    @SerialName("nom_affiche") val nomAffiche: String,
    val fonction: String? = null,
)

@Serializable
data class VersionFichier(
    val numero: Int,
    @SerialName("auteur_nom") val auteurNom: String = "",
    @SerialName("cree_le") val creeLe: String = "",
    val commentaire: String? = null,
    val taille: Long = 0,
    val etat: String = "",
    val courante: Boolean = false,
)

@Serializable
data class LigneCorbeille(
    /** `element` ou `dossier`, tel que la restauration l'attend. */
    val genre: String,
    val id: String,
    val nom: String,
    @SerialName("auteur_nom") val auteurNom: String = "",
    @SerialName("purge_le") val purgeLe: String = "",
)

@Serializable
data class MembreEspace(
    @SerialName("personne_id") val personneId: String,
    @SerialName("nom_affiche") val nomAffiche: String,
    val role: String = "lecteur",
)

@Serializable
data class DetailEspace(val espace: EspaceTravail, val membres: List<MembreEspace> = emptyList())

@Serializable
data class LienEspace(val url: String, val nom: String)

@Serializable
data class DepotEspace(
    val resultat: String = "",
    @SerialName("reservation_id") val reservationId: String,
    val url: String,
    @SerialName("en_tetes") val enTetes: List<List<String>> = emptyList(),
)

object Espaces {
    /** Plafond d'envoi depuis le téléphone (le serveur accepte 64 Mo depuis le web). */
    const val TAILLE_MAX = 25 * 1024 * 1024

    private val REFUSES = setOf("doc", "xls", "ppt")

    /** Message à afficher, ou `null` si le fichier peut partir. */
    fun refus(nom: String, taille: Int): String? {
        val ext = nom.substringAfterLast('.', "").lowercase()
        return when {
            ext in REFUSES -> "L'ancien format .$ext n'est pas accepté. Enregistrez-le en .${ext}x."
            taille == 0 -> "Ce fichier est vide."
            taille > TAILLE_MAX -> "Ce fichier dépasse 25 Mo : envoyez-le depuis le site."
            else -> null
        }
    }

    fun tailleLisible(octets: Long): String = when {
        octets >= 1_000_000 -> "${(octets + 500_000) / 1_000_000} Mo"
        octets >= 1_000 -> "${(octets + 500) / 1_000} Ko"
        else -> "$octets octets"
    }

    fun detail(f: FichierEspace): String = listOfNotNull(
        "Lien".takeIf { f.nature == "lien" },
        "Page".takeIf { f.nature == "page" },
        f.taille?.let(::tailleLisible),
        f.auteurNom.takeIf { it.isNotBlank() },
        "vérification antivirus en cours".takeIf { f.etat == "analyse" },
    ).joinToString(" · ")
}

suspend fun ApiClient.espaces(): List<EspaceTravail> = get("/espaces", ListSerializer(EspaceTravail.serializer()))

/** Crée « Mon espace » à la première visite, sinon le rend. */
suspend fun ApiClient.ouvrirMonEspace(): EspaceTravail = post("/espaces/mon-espace", "{}", EspaceTravail.serializer())

suspend fun ApiClient.contenuEspace(espaceId: String, dossierId: String? = null): ContenuEspace =
    get(
        "/espaces/${ApiClient.seg(espaceId)}/contenu" + (dossierId?.let { "?dossier_id=${ApiClient.q(it)}" } ?: ""),
        ContenuEspace.serializer(),
    )

suspend fun ApiClient.creerDossierEspace(espaceId: String, parentId: String?, nom: String, cle: String? = null): DossierEspace =
    post(
        "/espaces/${ApiClient.seg(espaceId)}/dossiers",
        buildJsonObject {
            parentId?.let { put("parent_id", it) }
            put("nom", nom.trim())
        }.toString(),
        DossierEspace.serializer(),
        cle = cle,
    )

suspend fun ApiClient.noteEspace(elementId: String): NoteEspace =
    get("/espaces/elements/${ApiClient.seg(elementId)}/note", NoteEspace.serializer())

suspend fun ApiClient.octetsFichierEspace(elementId: String, version: Int? = null): Pair<String, ByteArray> {
    val lien = get(
        "/espaces/elements/${ApiClient.seg(elementId)}/telechargement" + (version?.let { "?version=$it" } ?: ""),
        LienEspace.serializer(),
    )
    return lien.nom to octetsSignes(lien.url)
}

/**
 * Envoie un fichier : réservation, envoi direct à l'adresse signée, validation. Un nom déjà pris donne un second
 * fichier « (2) » : le téléphone n'écrase jamais rien et n'interroge pas en cours de route.
 */
suspend fun ApiClient.envoyerFichierEspace(
    espaceId: String,
    dossierId: String?,
    nom: String,
    mime: String?,
    octets: ByteArray,
) {
    val depot = post(
        "/espaces/${ApiClient.seg(espaceId)}/depots",
        buildJsonObject {
            dossierId?.let { put("dossier_id", it) }
            put("nom", nom)
            put("taille", octets.size)
            mime?.let { put("mime", it) }
            put("si_existe", "nouveau_fichier")
        }.toString(),
        DepotEspace.serializer(),
    )
    envoyerOctetsSignes(depot.url, depot.enTetes.mapNotNull { if (it.size == 2) it[0] to it[1] else null }, octets)
    postSansReponse("/espaces/depots/${ApiClient.seg(depot.reservationId)}/finaliser")
}

suspend fun ApiClient.colleguesEspace(recherche: String): List<CollegueEspace> =
    get("/espaces/collegues?q=${ApiClient.q(recherche.trim())}", ListSerializer(CollegueEspace.serializer()))

/** `droit` : `lecture` ou `ecriture`. */
suspend fun ApiClient.partagerFichierEspace(elementId: String, personneId: String, droit: String, cle: String? = null) {
    postSansReponse(
        "/espaces/partages",
        buildJsonObject {
            put("element_id", elementId)
            put(
                "destinataires",
                kotlinx.serialization.json.JsonArray(
                    listOf(
                        buildJsonObject {
                            put("destinataire_personne_id", personneId)
                            put("droit", droit)
                        },
                    ),
                ),
            )
        }.toString(),
        cle = cle,
    )
}

// ---------- Versions, corbeille, membres ----------

suspend fun ApiClient.versionsFichierEspace(elementId: String): List<VersionFichier> =
    get("/espaces/elements/${ApiClient.seg(elementId)}/versions", ListSerializer(VersionFichier.serializer()))

/** La version choisie redevient la version courante (l'historique est gardé). */
suspend fun ApiClient.restaurerVersionEspace(elementId: String, numero: Int, cle: String? = null) {
    postSansReponse("/espaces/elements/${ApiClient.seg(elementId)}/versions/$numero/restaurer", cle = cle)
}

suspend fun ApiClient.mettreFichierCorbeille(elementId: String, cle: String? = null) {
    postSansReponse("/espaces/elements/${ApiClient.seg(elementId)}/corbeille", cle = cle)
}

suspend fun ApiClient.mettreDossierCorbeille(dossierId: String, cle: String? = null) {
    postSansReponse("/espaces/dossiers/${ApiClient.seg(dossierId)}/corbeille", cle = cle)
}

suspend fun ApiClient.corbeilleEspace(espaceId: String): List<LigneCorbeille> =
    get("/espaces/${ApiClient.seg(espaceId)}/corbeille", ListSerializer(LigneCorbeille.serializer()))

suspend fun ApiClient.restaurerCorbeilleEspace(ligne: LigneCorbeille, cle: String? = null) {
    postSansReponse(
        "/espaces/corbeille/restaurer",
        buildJsonObject {
            put("genre", ligne.genre)
            put("id", ligne.id)
        }.toString(),
        cle = cle,
    )
}

suspend fun ApiClient.detailEspace(espaceId: String): DetailEspace =
    get("/espaces/${ApiClient.seg(espaceId)}", DetailEspace.serializer())

/** `role` : `lecteur`, `contributeur` ou `animateur`. Sert aussi à changer le rôle d'un membre. */
suspend fun ApiClient.ajouterMembreEspace(espaceId: String, personneId: String, role: String, cle: String? = null) {
    postSansReponse(
        "/espaces/${ApiClient.seg(espaceId)}/membres",
        buildJsonObject {
            put("personne_id", personneId)
            put("role", role)
        }.toString(),
        cle = cle,
    )
}

suspend fun ApiClient.retirerMembreEspace(espaceId: String, personneId: String, cle: String? = null) {
    deleteSansReponse("/espaces/${ApiClient.seg(espaceId)}/membres/${ApiClient.seg(personneId)}", cle)
}

suspend fun ApiClient.quitterEspace(espaceId: String, cle: String? = null) {
    postSansReponse("/espaces/${ApiClient.seg(espaceId)}/quitter", cle = cle)
}

// ---------- Module (registre) ----------

/** Espaces de travail (personnels ayant `espaces.utiliser`). */
val MODULE_ESPACES = Module("ESPACES", "Mes espaces", 177, "liste")

val DECLARATION_ESPACES = declarer(MODULE_ESPACES) { c ->
    c.profil != Profil.FAMILLE && c.profil != Profil.ELEVE && c.a("espaces.utiliser")
}
