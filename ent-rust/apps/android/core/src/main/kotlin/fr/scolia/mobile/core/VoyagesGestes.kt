package fr.scolia.mobile.core

import java.security.MessageDigest
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Base64
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Sorties scolaires : fil du voyage, carte d'assistance, espace famille, suivi des signatures ----------
// Sources : `ent-api/src/voyages_v0d.rs` (journal), `voyages_equipe.rs` (carte), `voyages_familles.rs` et
// `ent-types/src/voyages_familles.rs` (espace famille), `voyages_v1.rs` (exigences, relance). Le serveur décide des droits,
// des états et des consentements ; l'appli n'envoie rien sans confirmation de la personne.

private val PARIS: ZoneId = ZoneId.of("Europe/Paris")
private val DATE_HEURE: DateTimeFormatter = DateTimeFormatter.ofPattern("dd/MM/yyyy 'à' HH:mm").withZone(PARIS)

/** Instant du serveur (UTC) lu à l'heure de Paris. */
fun dateHeureParis(iso: String): String = runCatching { DATE_HEURE.format(Instant.parse(iso)) }.getOrDefault(iso)

private fun empreinte(texte: String): String =
    MessageDigest.getInstance("SHA-256").digest(texte.toByteArray()).joinToString("") { "%02x".format(it) }

// ----- Fil du voyage -----

/** `GET /voyages/{id}/journal/publications` : rendu seulement à qui peut publier. */
@Serializable
data class FilVoyage(
    val actif: Boolean = false,
    @SerialName("ferme_le") val fermeLe: String? = null,
    val publications: List<PublicationJournal> = emptyList(),
) {
    val ouvert: Boolean get() = actif && fermeLe == null
}

/** Participant proposé au marquage d'une photo (`GET /voyages/{id}/participants`). */
@Serializable
data class EleveDuVoyage(
    @SerialName("eleve_id") val eleveId: String,
    val nom: String = "",
    val prenom: String = "",
    /** Identifiant du participant (la route des pièces vues le demande) ; absent d'anciennes réponses. */
    val id: String = "",
    val classe: String? = null,
    /** État du participant tel que le serveur le rend (`bloque` : sans motif, jamais de cause côté mobile). */
    val etat: String = "",
)

/** Photo déjà préparée sur l'appareil (réduite et réencodée, donc sans métadonnées). */
class PhotoChoisie(val nom: String, val octets: ByteArray)

@Serializable
data class PhotoPublieeBody(val nom: String, val base64: String, val eleves: List<String>)

@Serializable
data class PublicationBody(
    val type: String,
    @SerialName("nature_point") val naturePoint: String? = null,
    val texte: String,
    @SerialName("aucun_eleve_identifiable") val aucunEleveIdentifiable: Boolean,
    val photos: List<PhotoPublieeBody>,
)

sealed interface PreparationPublication {
    data class Prete(val corps: PublicationBody) : PreparationPublication
    data class Refus(val message: String) : PreparationPublication
}

/**
 * Saisie d'une publication. Ce qui a été déclaré sur une photo (élèves cochés, « aucun élève identifiable ») ne vaut que
 * pour elle : remis à zéro à chaque nouvelle photo et après publication.
 */
data class BrouillonPublication(
    /** Vide = message ; sinon nature du point de situation. */
    val nature: String = "",
    val texte: String = "",
    val photo: PhotoChoisie? = null,
    val aucunEleve: Boolean = false,
    val visibles: Set<String> = emptySet(),
) {
    /** Le serveur refuse une photo sur un point de situation. */
    val photoPossible: Boolean get() = nature.isEmpty()

    fun avecPhoto(p: PhotoChoisie?) = copy(photo = p, aucunEleve = false, visibles = emptySet())

    fun avecNature(n: String) = if (n.isEmpty()) copy(nature = n) else copy(nature = n).avecPhoto(null)

    fun avecAucunEleve(v: Boolean) = copy(aucunEleve = v, visibles = emptySet())

    fun bascule(eleveId: String) = copy(visibles = if (eleveId in visibles) visibles - eleveId else visibles + eleveId)
}

object FilDuVoyage {
    val NATURES: List<Pair<String, String>> = listOf(
        "" to "Message",
        "depart" to "Départ",
        "arrivee" to "Arrivée",
        "changement_programme" to "Changement de programme",
    )

    const val TEXTE_MAX = 4000
    const val TEXTE_MAX_POINT = 300
    const val PHOTO_OCTETS_MAX = 8 * 1024 * 1024

    fun intitule(p: PublicationJournal): String =
        NATURES.firstOrNull { it.first.isNotEmpty() && it.first == p.naturePoint }?.second ?: "Message"

    fun titre(p: PublicationJournal): String =
        "${intitule(p)} · ${dateHeureParis(p.publieeLe)}" + if (p.retiree == true) " · retirée" else ""

    fun mentionMasquees(p: PublicationJournal): String? =
        p.photosMasquees?.takeIf { it > 0 }?.let { "$it photo(s) non montrée(s) aux familles, faute de consentement." }

    fun preparer(b: BrouillonPublication): PreparationPublication {
        val point = b.nature.isNotEmpty()
        val max = if (point) TEXTE_MAX_POINT else TEXTE_MAX
        val photo = b.photo.takeIf { b.photoPossible }
        if (b.texte.isBlank() && photo == null) {
            return PreparationPublication.Refus(if (point) "Écrivez un message." else "Écrivez un message ou choisissez une photo.")
        }
        if (b.texte.codePointCount(0, b.texte.length) > max) return PreparationPublication.Refus("Le message dépasse $max caractères.")
        if (photo != null && photo.octets.size > PHOTO_OCTETS_MAX) return PreparationPublication.Refus("Cette photo est trop lourde.")
        if (photo != null && !b.aucunEleve && b.visibles.isEmpty()) {
            return PreparationPublication.Refus("Cochez les élèves visibles sur la photo, ou indiquez qu'aucun n'est identifiable.")
        }
        val sansEleve = photo != null && b.aucunEleve
        val photos = listOfNotNull(
            photo?.let {
                PhotoPublieeBody(it.nom, Base64.getEncoder().encodeToString(it.octets), if (sansEleve) emptyList() else b.visibles.sorted())
            },
        )
        return PreparationPublication.Prete(
            PublicationBody(if (point) "point_de_situation" else "message", b.nature.ifEmpty { null }, b.texte, sansEleve, photos),
        )
    }

    /** La même publication renvoyée après une coupure garde la même clé d'idempotence. */
    fun intention(sortieId: String, c: PublicationBody): String =
        "voyage-fil:$sortieId:" + empreinte("${c.type}|${c.naturePoint}|${c.texte}|${c.aucunEleveIdentifiable}|${c.photos}")
}

private fun chemin(sortieId: String) = "/voyages/${ApiClient.seg(sortieId)}"

suspend fun ApiClient.filVoyage(id: String): FilVoyage = get("${chemin(id)}/journal/publications", FilVoyage.serializer())

suspend fun ApiClient.ouvrirFilVoyage(id: String, cle: String? = null) =
    envoyerSansReponse("POST", "${chemin(id)}/journal/activer", "{}", cle)

suspend fun ApiClient.fermerFilVoyage(id: String, cle: String? = null) =
    envoyerSansReponse("POST", "${chemin(id)}/journal/fermer", "{}", cle)

suspend fun ApiClient.publierFilVoyage(id: String, corps: PublicationBody, cle: String? = null) =
    envoyerSansReponse("POST", "${chemin(id)}/journal/publications", json.encodeToString(PublicationBody.serializer(), corps), cle)

/** Prévient les familles des participants qu'une publication est à lire (une fois par famille). */
suspend fun ApiClient.prevenirPublicationVoyage(id: String, publication: String, cle: String? = null) =
    envoyerSansReponse("POST", "${chemin(id)}/journal/publications/${ApiClient.seg(publication)}/prevenir", "{}", cle)

suspend fun ApiClient.retirerPublicationVoyage(id: String, publication: String, cle: String? = null) =
    envoyerSansReponse("POST", "${chemin(id)}/journal/publications/${ApiClient.seg(publication)}/retirer", "{}", cle)

suspend fun ApiClient.photoFilVoyage(id: String, photo: String): ByteArray =
    getOctets("${chemin(id)}/journal/photos/${ApiClient.seg(photo)}")

suspend fun ApiClient.elevesDuVoyage(id: String): List<EleveDuVoyage> =
    get("${chemin(id)}/participants", ListSerializer(EleveDuVoyage.serializer()))

// ----- Fichiers déposés (carte d'assistance, pièces des familles) -----

enum class NatureFichier { PDF, IMAGE, AUTRE }

object FichiersVoyage {
    val TYPES_CHOISIS = arrayOf("application/pdf", "image/jpeg", "image/png")
    const val MESSAGE_REFUS = "Fichier refusé : PDF ou photo, de taille raisonnable."

    fun nature(octets: ByteArray): NatureFichier {
        fun commence(vararg o: Int) = octets.size > o.size && o.indices.all { octets[it] == o[it].toByte() }
        return when {
            commence(0x25, 0x50, 0x44, 0x46) -> NatureFichier.PDF
            commence(0xFF, 0xD8) || commence(0x89, 0x50, 0x4E, 0x47) -> NatureFichier.IMAGE
            else -> NatureFichier.AUTRE
        }
    }

    /** Nom envoyé : celui du fichier choisi, avec l'extension de ce qui part réellement (une photo est réencodée en JPEG). */
    fun nomDepot(choisi: String?, prepare: String): String {
        val extension = prepare.substringAfterLast('.', "jpg")
        val base = choisi.orEmpty().substringAfterLast('/').substringAfterLast('\\').substringBeforeLast('.')
            .filter { !it.isISOControl() }.trim().take(100)
        return "${base.ifEmpty { "document" }}.$extension"
    }

    fun mime(nom: String): String = if (nom.endsWith(".pdf", ignoreCase = true)) "application/pdf" else "image/jpeg"

    fun base64(octets: ByteArray): String = Base64.getEncoder().encodeToString(octets)

    fun intention(prefixe: String, octets: ByteArray): String = "$prefixe:" + empreinte(base64(octets))
}

// ----- Carte d'assistance -----

@Serializable
data class CarteAssistance(val nom: String? = null, @SerialName("peut_deposer") val peutDeposer: Boolean = false)

@Serializable
data class CarteBody(
    val nom: String,
    @SerialName("mime_type") val mimeType: String,
    @SerialName("contenu_base64") val contenuBase64: String,
)

suspend fun ApiClient.carteAssistance(id: String): CarteAssistance = get("${chemin(id)}/carte-assistance", CarteAssistance.serializer())

suspend fun ApiClient.contenuCarteAssistance(id: String): ByteArray = getOctets("${chemin(id)}/carte-assistance/fichier")

suspend fun ApiClient.deposerCarteAssistance(id: String, nom: String, octets: ByteArray, cle: String? = null): CarteAssistance =
    put(
        "${chemin(id)}/carte-assistance",
        json.encodeToString(CarteBody.serializer(), CarteBody(nom, FichiersVoyage.mime(nom), FichiersVoyage.base64(octets))),
        CarteAssistance.serializer(),
        cle = cle,
    )

// ----- Espace famille d'une sortie -----

@Serializable
data class InfoFamille(
    val programme: String? = null,
    val valise: String? = null,
    @SerialName("argent_prevoir") val argentPrevoir: String? = null,
    @SerialName("demander_panier") val demanderPanier: Boolean = false,
    @SerialName("demander_telephone") val demanderTelephone: Boolean = false,
)

@Serializable
data class PieceDemandee(
    val id: String,
    val libelle: String,
    val consigne: String? = null,
    @SerialName("date_limite") val dateLimite: String? = null,
)

@Serializable
data class DepotPiece(
    val id: String = "",
    @SerialName("piece_id") val pieceId: String,
    /** Absent quand un autre compte a déposé : le fichier ne se relit pas ici. */
    val nom: String? = null,
    @SerialName("depose_le") val deposeLe: String = "",
)

@Serializable
data class EtapeFamille(val debut: String, val lieu: String? = null)

@Serializable
data class EnfantSortie(
    @SerialName("participant_id") val participantId: String,
    val prenom: String,
    @SerialName("peut_repondre") val peutRepondre: Boolean = false,
    val panier: String? = null,
    val telephone: String? = null,
    val depots: List<DepotPiece> = emptyList(),
)

/** Réunion d'information des parents (`reunion` de la page famille) ; `deplacee` : la date a changé au moins une fois. */
@Serializable
data class ReunionFamille(
    @SerialName("planifiee_le") val planifieeLe: String,
    val lieu: String = "",
    val deplacee: Boolean = false,
)

/** `GET /voyages-familles/{id}`. */
@Serializable
data class PageSortieFamille(
    @SerialName("sortie_id") val sortieId: String,
    val titre: String,
    val debut: String,
    val fin: String,
    val lieu: String? = null,
    @SerialName("point_rendez_vous") val pointRendezVous: String? = null,
    @SerialName("consignes_transport") val consignesTransport: String? = null,
    @SerialName("prix_centimes") val prixCentimes: Long? = null,
    @SerialName("paiement_modalites") val paiementModalites: String? = null,
    val etapes: List<EtapeFamille> = emptyList(),
    val info: InfoFamille = InfoFamille(),
    val pieces: List<PieceDemandee> = emptyList(),
    val enfants: List<EnfantSortie> = emptyList(),
    @SerialName("reponses_ouvertes") val reponsesOuvertes: Boolean = false,
    val reunion: ReunionFamille? = null,
)

/** Champ absent = inchangé ; téléphone vide = effacé. */
@Serializable
data class ReponseSortieBody(val panier: String? = null, val telephone: String? = null)

@Serializable
data class DepotPieceBody(val nom: String, @SerialName("contenu_base64") val contenuBase64: String)

object EspaceFamilleSortie {
    const val PANIER_ETABLISSEMENT = "etablissement"
    const val PANIER_FAMILLE = "famille"

    fun libellePanier(choix: String?): String = when (choix) {
        PANIER_ETABLISSEMENT -> "Choix actuel : panier préparé par l'établissement."
        PANIER_FAMILLE -> "Choix actuel : repas préparé à la maison."
        else -> "Aucun choix pour le moment."
    }

    fun informations(p: PageSortieFamille): List<String> = listOfNotNull(
        "Du ${dateHeureParis(p.debut)} au ${dateHeureParis(p.fin)}",
        p.lieu?.let { "Lieu : $it" },
        p.pointRendezVous?.let { "Rendez-vous : $it" },
        p.consignesTransport?.let { "Transport : $it" },
        p.prixCentimes?.let { "Participation demandée : ${Voyages.euros(it)}" },
        p.paiementModalites?.let { "Paiement : $it" },
    ) + p.etapes.map { "${dateHeureParis(it.debut)} ${it.lieu.orEmpty()}".trim() }

    fun textesOrganisateur(i: InfoFamille): List<Pair<String, String>> = listOf(
        "Programme" to i.programme,
        "Dans la valise" to i.valise,
        "Argent à prévoir" to i.argentPrevoir,
    ).mapNotNull { (titre, texte) -> texte?.takeIf { it.isNotBlank() }?.let { titre to it } }

    /** « Réunion d'information des parents : 05/12/2026 à 18 h 30 · Salle 3 (date modifiée) » ; `null` sans réunion. */
    fun libelleReunion(r: ReunionFamille?): String? = r?.let {
        "Réunion d'information des parents : ${dateHeureParis(it.planifieeLe)}" +
            (if (it.lieu.isNotBlank()) " · ${it.lieu}" else "") + (if (it.deplacee) " (date modifiée)" else "")
    }

    fun depot(e: EnfantSortie, pieceId: String): DepotPiece? = e.depots.firstOrNull { it.pieceId == pieceId }

    fun etatPiece(d: DepotPiece?): String = if (d == null) "À déposer" else "Reçu le ${dateHeureParis(d.deposeLe)}"

    fun dateLimite(p: PieceDemandee): String? = p.dateLimite?.let { d ->
        "Pour le " + runCatching { LocalDate.parse(d).format(DateTimeFormatter.ofPattern("dd/MM/yyyy")) }.getOrDefault(d)
    }
}

private fun cheminFamille(sortieId: String, participant: String) =
    "/voyages-familles/${ApiClient.seg(sortieId)}/enfants/${ApiClient.seg(participant)}"

suspend fun ApiClient.pageSortieFamille(id: String): PageSortieFamille =
    get("/voyages-familles/${ApiClient.seg(id)}", PageSortieFamille.serializer())

suspend fun ApiClient.repondreSortie(id: String, participant: String, r: ReponseSortieBody, cle: String? = null) =
    envoyerSansReponse("PUT", "${cheminFamille(id, participant)}/reponse", json.encodeToString(ReponseSortieBody.serializer(), r), cle)

suspend fun ApiClient.deposerPieceSortie(id: String, participant: String, piece: String, nom: String, octets: ByteArray, cle: String? = null) =
    envoyerSansReponse(
        "PUT",
        "${cheminFamille(id, participant)}/pieces/${ApiClient.seg(piece)}",
        json.encodeToString(DepotPieceBody.serializer(), DepotPieceBody(nom, FichiersVoyage.base64(octets))),
        cle,
    )

suspend fun ApiClient.relirePieceSortie(id: String, participant: String, piece: String): ByteArray =
    getOctets("${cheminFamille(id, participant)}/pieces/${ApiClient.seg(piece)}")

/** L'autorisation de sortie du territoire préparée (PDF) : en mémoire seulement ; le serveur juge le droit (titulaire de l'autorité parentale, mineur). */
suspend fun ApiClient.astEnfantSortie(sortieId: String, participant: String): ByteArray =
    getOctets("/voyages/famille/${ApiClient.seg(sortieId)}/participants/${ApiClient.seg(participant)}/ast")

// ----- Pièce d'identité vue (encadrement) : seule la mention « vue » est notée, aucune photo, aucune copie -----

@Serializable
data class PieceVueBody(@SerialName("type_piece") val typePiece: String)

object PiecesVues {
    val TYPES: List<Pair<String, String>> = listOf(
        "cni" to "Carte nationale d'identité",
        "passeport" to "Passeport",
        "titre_sejour" to "Titre de séjour",
    )

    /** Bloqué : le serveur n'en donne pas la cause et le mobile n'en cherche pas. */
    fun etatBloque(e: EleveDuVoyage): Boolean = e.etat == "bloque"

    fun detail(e: EleveDuVoyage): String =
        listOfNotNull(e.classe?.takeIf { it.isNotBlank() }, if (etatBloque(e)) "Bloqué" else Sorties.libelleParticipant(e.etat).takeIf { e.etat.isNotBlank() })
            .joinToString(" · ")

    fun question(e: EleveDuVoyage, type: String): String =
        "Confirmer que vous avez vu la pièce d'identité de ${e.prenom} ${e.nom} (${TYPES.firstOrNull { it.first == type }?.second ?: type}) ? " +
            "Seule la mention « vue » est notée : aucune photo n'est prise, aucune copie n'est conservée."
}

suspend fun ApiClient.noterPieceVue(id: String, participant: String, type: String, cle: String? = null) =
    envoyerSansReponse(
        "POST",
        "/voyages/${ApiClient.seg(id)}/participants/${ApiClient.seg(participant)}/pieces-vues",
        json.encodeToString(PieceVueBody.serializer(), PieceVueBody(type)),
        cle,
    )

// ----- Suivi des signatures et relance -----

@Serializable
data class CelluleSuivi(val code: String, val etat: String)

@Serializable
data class LigneSuivi(
    @SerialName("participant_id") val participantId: String,
    val nom: String = "",
    val prenom: String = "",
    val classe: String? = null,
    val etat: String = "",
    val cellules: List<CelluleSuivi> = emptyList(),
    val manque: Boolean = false,
)

@Serializable
data class CampagneSuivi(val statut: String = "")

/** `GET /voyages/{id}/exigences`. */
@Serializable
data class SuiviSignatures(val campagne: CampagneSuivi? = null, val lignes: List<LigneSuivi> = emptyList())

@Serializable
data class ApercuRelance(
    @SerialName("destinataires_comptes") val destinatairesComptes: Long = 0,
    @SerialName("destinataires_sans_compte") val destinatairesSansCompte: Long = 0,
    @SerialName("participants_concernes") val participantsConcernes: Long = 0,
)

object Signatures {
    val FILTRES: List<Pair<String, String>> = listOf(
        "tous" to "Tous les élèves",
        "incomplets" to "Dossier incomplet",
        "refus" to "Refus",
        "bloques" to "Bloqués",
        "revoir" to "Signature à revoir",
        "prets" to "Prêts",
    )

    fun garder(l: LigneSuivi, filtre: String): Boolean = when (filtre) {
        "incomplets" -> l.manque
        "refus" -> l.cellules.any { it.etat == "refusee" }
        "bloques" -> l.etat == "bloque"
        "revoir" -> l.cellules.any { it.etat == "a_revoir" }
        "prets" -> l.etat == "pret"
        else -> true
    }

    fun libelleExigence(code: String): String = when (code) {
        "autorisation_participation" -> "Autorisation"
        "autorisation_soins" -> "Soins"
        "droit_image" -> "Image"
        "desaccord_titulaire" -> "Désaccord"
        else -> "Pièce"
    }

    fun libelleEtat(etat: String): String = when (etat) {
        "attendue" -> "attendue"
        "remplie" -> "reçue"
        "refusee" -> "refusée"
        "a_revoir" -> "à revoir"
        "derogee" -> "dispensée"
        "levee" -> "levé"
        else -> "à suivre"
    }

    fun nom(l: LigneSuivi): String = "${l.prenom} ${l.nom}".trim() + (l.classe?.let { " · $it" } ?: "")

    fun detail(l: LigneSuivi): String =
        l.cellules.joinToString(", ") { "${libelleExigence(it.code)} ${libelleEtat(it.etat)}" } +
            if (l.etat == "bloque") " · bloqué" else ""

    fun resume(s: SuiviSignatures): String =
        "${s.lignes.size} élève(s), ${s.lignes.count { it.manque }} dossier(s) incomplet(s), ${s.lignes.count { garder(it, "refus") }} refus."

    fun relancePossible(s: SuiviSignatures): Boolean = s.campagne?.statut == "ouverte"

    fun texteApercu(a: ApercuRelance): String =
        "${a.participantsConcernes} élève(s) sans autorisation : ${a.destinatairesComptes} compte(s) recevront la relance." +
            if (a.destinatairesSansCompte > 0) "\n${a.destinatairesSansCompte} responsable(s) sans compte : à relancer par courrier." else ""
}

suspend fun ApiClient.suiviSignatures(id: String): SuiviSignatures = get("${chemin(id)}/exigences", SuiviSignatures.serializer())

suspend fun ApiClient.apercuRelanceVoyage(id: String): ApercuRelance = get("${chemin(id)}/relance/apercu", ApercuRelance.serializer())

/** Envoie la relance : à n'appeler qu'après l'aperçu lu et confirmé par la personne. */
suspend fun ApiClient.relancerVoyage(id: String, cle: String? = null): ApercuRelance =
    post("${chemin(id)}/relance", """{"confirme":true}""", ApercuRelance.serializer(), cle = cle)
