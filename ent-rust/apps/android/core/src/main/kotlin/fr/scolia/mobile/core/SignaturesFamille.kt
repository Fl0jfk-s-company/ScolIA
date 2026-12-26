package fr.scolia.mobile.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// Signatures de la famille (et de l'élève majeur) depuis l'appli : PAI (`POST /sante/pai-v2/{id}/signatures`) et carnet de
// correspondance (`POST /carnet/{id}/signer`). Le serveur juge tout (titulaire, version encore à signer, empreinte) ; l'appli montre ce
// que la signature engage, demande une confirmation et envoie l'empreinte de la version lue. Rien n'est gardé hors ligne.

@Serializable
data class SignaturePaiCorps(val version: Int, val empreinte: String, val partie: String)

/** Réponse de signature d'un PAI : l'appli recharge la lecture, elle n'exploite que l'état. */
@Serializable
data class PaiSigne(val id: String = "", val etat: String = "")

@Serializable
data class CarnetSigne(val id: String = "", @SerialName("signe_at") val signeAt: String? = null)

object SignaturesFamille {
    const val SIGNE_PAI = "Signature enregistrée."
    const val SIGNE_CARNET = "Carnet signé."
    const val MENTION_PAI = "En signant, vous confirmez avoir lu cette version du PAI. Le détail médical reste au cercle de soins."

    /** Partie que cette personne peut signer sur cette version, ou `null` (rien à signer, ou pas son rôle). Le serveur revérifie. */
    fun partieASigner(p: PaiDeLEleve, v: VersionDuPai): String? = when {
        v.statut != "a_signer" || v.empreinte.isBlank() -> null
        p.lecture == "titulaire" && "titulaire" in v.manquantes -> "titulaire"
        p.lecture == "eleve" && "eleve" in v.manquantes -> "eleve"
        else -> null
    }

    fun libelleSorties(code: String): String = when (code) {
        "sans_nuitee" -> "Sorties sans nuitée"
        "avec_nuitee" -> "Sorties avec nuitée"
        "avec_conditions" -> "Sorties sous conditions"
        "" -> "Sorties : non précisé"
        else -> code
    }

    /** Lignes lues avant de signer : sorties, ordonnance, consignes du catalogue. */
    fun resume(v: VersionDuPai): List<String> = buildList {
        add(libelleSorties(v.sorties))
        if (v.ordonnanceRequise) add("Ordonnance requise")
        v.consignes.forEach { if (it.libelle.isNotBlank()) add(it.libelle) }
    }

    fun famillePai(p: PaiDeLEleve) = "pai-signature:${p.id}:"
    fun intentionPai(p: PaiDeLEleve, v: VersionDuPai, partie: String) = famillePai(p) + "v${v.version}:$partie"
    fun intentionCarnet(entreeId: String) = "carnet-signature:$entreeId"
}

suspend fun ApiClient.signerPai(p: PaiDeLEleve, v: VersionDuPai, partie: String, cle: String? = null): PaiSigne =
    post(
        "/sante/pai-v2/${ApiClient.seg(p.id)}/signatures",
        json.encodeToString(SignaturePaiCorps.serializer(), SignaturePaiCorps(v.version, v.empreinte, partie)),
        PaiSigne.serializer(),
        cle = cle,
    )

suspend fun ApiClient.signerCarnet(entreeId: String, cle: String? = null): CarnetSigne =
    post("/carnet/${ApiClient.seg(entreeId)}/signer", "{}", CarnetSigne.serializer(), cle = cle)
