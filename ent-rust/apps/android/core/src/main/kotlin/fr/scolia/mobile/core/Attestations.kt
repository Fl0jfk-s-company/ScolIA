package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

// ---------- Attestations de paiement de la famille (socle 25, lot P10) ----------
// Sources : `ent-types/src/paiements_attestation.rs` (`AttestationDto`, `LigneAttestationDto`), `ent-api/src/paiements_attestation.rs`
// (`GET /paiements/mes-attestations`). Le serveur ne renvoie que les attestations délivrées au nom du payeur connecté : jamais « de la
// famille », rien sur l'autre payeur. La délivrance reste au web (choix de la période et de l'élève). Aucun IBAN.

@Serializable
data class LigneAttestation(
    val rang: Int = 0,
    @SerialName("eleve_libelle") val eleveLibelle: String? = null,
    val categorie: String = "",
    val jour: String? = null,
    @SerialName("montant_centimes") val montantCentimes: Long = 0,
)

@Serializable
data class AttestationFamille(
    val id: String,
    val numero: String,
    @SerialName("type_attestation") val typeAttestation: String = "",
    @SerialName("periode_debut") val periodeDebut: String = "",
    @SerialName("periode_fin") val periodeFin: String = "",
    @SerialName("total_centimes") val totalCentimes: Long = 0,
    val empreinte: String = "",
    @SerialName("delivre_le") val delivreLe: String = "",
    val lignes: List<LigneAttestation> = emptyList(),
    val conforme: Boolean = true,
)

val MODULE_MES_ATTESTATIONS = Module("MES_ATTESTATIONS", "Mes attestations", 109, "valide")

val declarationAttestations = declarer(MODULE_MES_ATTESTATIONS) { it.profil == Profil.FAMILLE }

/** Logique d'écran pure (testée hors Android). Le serveur reste la référence pour toute règle. */
object Attestations {
    fun libelleType(t: String) = when (t) {
        "paiement" -> "Attestation de paiement"
        "frais_garde" -> "Attestation de frais de garde"
        "situation" -> "Attestation de situation"
        "releve" -> "Relevé de compte"
        else -> "Attestation"
    }

    fun libelleCategorie(c: String) = when (c) {
        "garderie" -> "Garderie"
        "cantine" -> "Cantine"
        "scolarite" -> "Scolarité"
        else -> c.replaceFirstChar { it.uppercase() }.replace('_', ' ')
    }

    fun titre(a: AttestationFamille) = "${libelleType(a.typeAttestation)} ${a.numero} · ${Recus.euros(a.totalCentimes)}"

    fun periode(a: AttestationFamille) = "Du ${Recus.date(a.periodeDebut)} au ${Recus.date(a.periodeFin)}"

    fun libelleLigne(l: LigneAttestation): String {
        val eleve = l.eleveLibelle?.takeIf { it.isNotBlank() }?.let { "$it · " } ?: ""
        return "$eleve${libelleCategorie(l.categorie)} : ${Recus.euros(l.montantCentimes)}"
    }

    /** Les plus récentes d'abord. */
    fun ordonnees(l: List<AttestationFamille>) = l.sortedWith(compareByDescending<AttestationFamille> { it.delivreLe }.thenByDescending { it.numero })

    fun alerteConformite(a: AttestationFamille) = if (a.conforme) null else "Le contenu de cette attestation ne correspond plus à son empreinte : signalez-le à l'établissement."
}

suspend fun ApiClient.mesAttestations(): List<AttestationFamille> =
    get("/paiements/mes-attestations", ListSerializer(AttestationFamille.serializer()))
