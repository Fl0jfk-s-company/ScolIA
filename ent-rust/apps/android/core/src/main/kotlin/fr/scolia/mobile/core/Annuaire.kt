package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.time.LocalDate
import java.time.format.DateTimeFormatter

/**
 * Annuaire interne et « Mon service » (personnels, socle 6, lot P12) : logique d'écran pure. Le serveur décide de tout
 * (droit `personnels.annuaire`, états visibles, jamais de téléphone) ; ici on ne fait que préparer la recherche et dire
 * les heures en clair. Miroir : `Annuaire.swift`.
 */
object Annuaire {
    /** Annuaire interne des collègues (droit `personnels.annuaire`). */
    val MODULE = Module("ANNUAIRE", "Annuaire", 133, "personne")

    /** Mes services et mes heures : l'enseignant (portée « mes classes / mes groupes »). */
    val MODULE_SERVICE = Module("MON_SERVICE", "Mon service", 134, "calendrier")

    val DECLARATION: DeclarationModule = declarer(MODULE) { c -> c.profil == Profil.PERSONNEL && c.a("personnels.annuaire") }

    val DECLARATION_SERVICE: DeclarationModule = declarer(MODULE_SERVICE) { c -> c.profil == Profil.PERSONNEL && c.enseigne }

    const val RECHERCHE_MAX = 100
    const val LIMITE = 50

    /** Recherche telle que le serveur la recevra : une ligne, caractères de contrôle changés en espace, bornée. */
    fun recherche(saisie: String): String =
        buildString { saisie.forEach { c -> append(if (c.isISOControl()) ' ' else c) } }.trim().take(RECHERCHE_MAX)

    /** Une ligne d'annuaire : le nom, la fonction ; un agent qui n'est pas en poste est dit. */
    fun ligne(a: AgentResume): String {
        val fonction = a.fonctionLibelle?.takeIf { it.isNotBlank() }
        val etat = when (a.etat) {
            "prevu" -> "arrivée prévue"
            "suspendu" -> "accès suspendu"
            "parti" -> "parti"
            else -> null
        }
        return listOfNotNull(a.nomAffiche, fonction, etat).joinToString(" · ")
    }

    /** « Est-il là ? » se demande pour un collègue en poste qui a un compte, avec le droit `edt.maintenant_lire`. */
    fun presenceDemandable(a: AgentResume, espace: Espace): Boolean = espace.presence && a.userId != null && a.etat == "actif"

    /** Le serveur ne dit que « entre son premier et son dernier cours » : jamais où est la personne. */
    fun phrasePresence(p: PresenceProfesseur): String =
        if (p.present) "Présence prévue en ce moment, d'après l'emploi du temps." else "Pas de cours prévu en ce moment."

    /** Heures en clair : `3 h`, `1,5 h`. */
    fun heures(h: Double): String {
        val t = if (h % 1.0 == 0.0) h.toLong().toString() else "%.2f".format(java.util.Locale.FRANCE, h).trimEnd('0').trimEnd(',')
        return "$t h"
    }

    private val JOUR = DateTimeFormatter.ofPattern("dd/MM/uuuu")

    private fun jour(iso: String?): String? = iso?.let { runCatching { LocalDate.parse(it.take(10)).format(JOUR) }.getOrNull() }

    /** Une ligne de service : `Mathématiques · 3 h par semaine · du 01/09/2026 au 04/07/2027`. */
    fun ligneService(s: ServiceAgent): String {
        val titre = s.matiereLibelle.ifBlank { "Service" }
        val volume = s.heuresHebdo?.let { "${heures(it)} par semaine" } ?: s.heuresAnnuelles?.let { "${heures(it)} par an" }
        val du = jour(s.du)
        val au = jour(s.au)
        val periode = when {
            du != null && au != null -> "du $du au $au"
            du != null -> "depuis le $du"
            au != null -> "jusqu'au $au"
            else -> null
        }
        return listOfNotNull(titre, volume, periode, if (s.vacant) "sans intervenant" else null).joinToString(" · ")
    }

    /** Heures attribuées et dues : `18 h attribuées sur 18 h dues`, ou sans la part due si elle n'est pas renseignée. */
    fun bilanHeures(m: MesServices): String =
        m.heuresDues?.let { "${heures(m.heuresAttribuees)} attribuées sur ${heures(it)} dues" } ?: "${heures(m.heuresAttribuees)} attribuées"

    fun libelleAlerte(code: String): String = when (code) {
        "hors_engagement" -> "Un service dépasse votre engagement."
        "heures_depassees" -> "Vous avez plus d'heures attribuées que d'heures dues."
        "doublon_probable" -> "Deux services se ressemblent : à vérifier avec la direction."
        "vacant" -> "Un service n'a pas d'intervenant."
        else -> "Point à vérifier avec la direction."
    }
}

// ---------- Annuaire et mon service (personnels, socle 6, lot P12) ----------
// Source : `ent-types/src/personnels.rs` (`AgentResumeDto`) et `personnels_services.rs` (`MesServicesDto`, `ServiceDto`).

/** Une ligne de l'annuaire interne : jamais de téléphone ; l'e-mail est réservé à l'annuaire interne. */
@Serializable
data class AgentResume(
    @SerialName("agent_id") val agentId: String,
    @SerialName("nom_affiche") val nomAffiche: String,
    @SerialName("fonction_libelle") val fonctionLibelle: String? = null,
    /** `prevu`, `actif`, `suspendu`, `parti`. */
    val etat: String = "actif",
    val email: String? = null,
    /** Compte rattaché : sert seulement à demander si la personne est là. */
    @SerialName("user_id") val userId: String? = null,
    @SerialName("identite_restreinte") val identiteRestreinte: Boolean = false,
)

/** `GET /edt/maintenant/professeurs/{id}`. */
@Serializable
data class PresenceProfesseur(val present: Boolean = false)

/** Un service de l'agent connecté (matière, modalité, volume horaire). */
@Serializable
data class ServiceAgent(
    val id: String,
    @SerialName("matiere_libelle") val matiereLibelle: String = "",
    val modalite: String = "",
    val code: String? = null,
    @SerialName("heures_hebdo") val heuresHebdo: Double? = null,
    @SerialName("heures_annuelles") val heuresAnnuelles: Double? = null,
    val du: String? = null,
    val au: String? = null,
    val etat: String = "",
    val vacant: Boolean = false,
)

/** Alerte de cohérence : jamais bloquante. */
@Serializable
data class AlerteService(val code: String)

/** `GET /personnels/moi/services` : mes services, mes heures attribuées et dues. */
@Serializable
data class MesServices(
    val le: String,
    val services: List<ServiceAgent> = emptyList(),
    @SerialName("heures_attribuees") val heuresAttribuees: Double = 0.0,
    @SerialName("heures_dues") val heuresDues: Double? = null,
    val alertes: List<AlerteService> = emptyList(),
)

// ---------- Annuaire et mon service (personnels, socle 6, lot P12) ----------

/** Annuaire interne des agents en poste (`personnels.annuaire`) ; `q` : nom ou fonction, `limite` : 50 au plus côté écran. */
suspend fun ApiClient.annuaire(recherche: String, limite: Int = 50): List<AgentResume> =
    get("/personnels/annuaire?q=${ApiClient.q(recherche)}&limite=$limite", ListSerializer(AgentResume.serializer()))

/** Mes services de l'année, mes heures attribuées et dues (portée « moi » : tout le personnel). */
suspend fun ApiClient.mesServices(): MesServices = get("/personnels/moi/services", MesServices.serializer())

/** Présence prévue d'un collègue en ce moment (`edt.maintenant_lire` : direction, vie scolaire, accueil). */
suspend fun ApiClient.presenceMaintenant(userId: String): PresenceProfesseur =
    get("/edt/maintenant/professeurs/${ApiClient.seg(userId)}", PresenceProfesseur.serializer())
