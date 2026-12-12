package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Personnes autorisées et contacts d'urgence de l'enfant, côté famille (socle 4 ; MQ-211, MB8c) ----------
// Sources : `ent-types/src/dossier.rs` (`ContactUrgenceDto`, `PersonneDto`), `ent-api/src/dossier.rs`
// (`GET /dossier/eleves/{id}/contacts`), `ent-db/src/dossier_personnes.rs` (`contacts_eleve_for_actor`) et la migration 122
// (`statut` : `valide` ou `propose`). **Lecture seule** : ajouter ou retirer une personne autorisée à récupérer l'enfant
// engage la sécurité de l'enfant et reste au guichet ou sur le web (confirmation par l'établissement). Le serveur juge
// qui peut lire ; un refus (403) s'affiche tel quel. Jamais en cache hors ligne (coordonnées de tiers).

/** Une personne : seules les coordonnées que le serveur accorde au lecteur sont présentes. */
@Serializable
data class PersonneContact(
    val id: String,
    val nom: String,
    val prenom: String? = null,
    val civilite: String? = null,
    val telephone: String? = null,
    @SerialName("telephone_2") val telephone2: String? = null,
)

/** `GET /dossier/eleves/{id}/contacts`. `statut` : `valide`, ou `propose` (saisi par un responsable, à valider par l'établissement). */
@Serializable
data class ContactEleve(
    val id: String,
    val personne: PersonneContact,
    val relation: String = "",
    val ordre: Int = 1,
    @SerialName("peut_recuperer") val peutRecuperer: Boolean = false,
    val statut: String = "valide",
    val commentaire: String? = null,
)

object PersonnesAutorisees {
    /** Aucune lecture ne doit passer par le cache hors ligne. */
    const val PREFIXE_CHEMINS = "/dossier/"

    fun nom(c: ContactEleve): String =
        listOfNotNull(c.personne.civilite, c.personne.prenom, c.personne.nom.takeIf { it.isNotBlank() }).filter { it.isNotBlank() }.joinToString(" ")

    /**
     * Une personne n'est « autorisée à récupérer l'enfant » que si l'établissement a **validé** la saisie : une proposition
     * non validée n'ouvre aucun droit à la grille (le serveur reste seul juge à la sortie).
     */
    fun autorisee(c: ContactEleve) = c.peutRecuperer && c.statut == "valide"

    fun enAttente(c: ContactEleve) = c.statut == "propose"

    fun libelleStatut(c: ContactEleve): String = when {
        enAttente(c) -> "En attente de confirmation par l'établissement"
        autorisee(c) -> "Autorisée à récupérer l'enfant"
        else -> "Contact d'urgence seulement"
    }

    /** Personnes autorisées d'abord, puis par ordre d'appel, puis par nom (ordre stable). */
    fun ordonner(l: List<ContactEleve>): List<ContactEleve> =
        l.sortedWith(compareByDescending<ContactEleve> { autorisee(it) }.thenBy { it.ordre }.thenBy { nom(it).lowercase() })

    fun nbAutorisees(l: List<ContactEleve>) = l.count { autorisee(it) }

    /** Numéros à afficher, sans doublon ni vide. */
    fun telephones(c: ContactEleve): List<String> =
        listOfNotNull(c.personne.telephone, c.personne.telephone2).map { it.trim() }.filter { it.isNotEmpty() }.distinct()

    fun detail(c: ContactEleve): String =
        listOf(c.relation.trim().replaceFirstChar { it.uppercase() }, libelleStatut(c)).filter { it.isNotBlank() }.joinToString(" · ")

    const val MENTION_WEB = "Pour ajouter ou retirer une personne autorisée à récupérer votre enfant, adressez-vous au secrétariat : l'établissement confirme chaque changement."
}

suspend fun ApiClient.contactsEleve(eleveId: String): List<ContactEleve> =
    get("/dossier/eleves/${ApiClient.seg(eleveId)}/contacts", ListSerializer(ContactEleve.serializer()))

// ---------- Module (registre) ----------

/** Personnes autorisées et contacts d'urgence de l'enfant (socle 4), en lecture, pour la famille. */
val MODULE_PERSONNES_AUTORISEES = Module("PERSONNES_AUTORISEES", "Personnes autorisées", 200, "personne")

val DECLARATION_PERSONNES_AUTORISEES = declarer(MODULE_PERSONNES_AUTORISEES) { it.profil == Profil.FAMILLE }
