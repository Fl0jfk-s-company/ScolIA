package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.core.accuserConvocation
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.EleveAmenage
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.InclusionIn10b
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MaConvocation
import fr.scolia.mobile.core.mesConvocations
import fr.scolia.mobile.core.mesElevesAmenages

// Inclusion (socle 35, IN10b). Mêmes règles que l'IN10a : santé indirecte, lecture à chaque ouverture auprès du serveur
// (jamais le cache hors ligne), aucun rafraîchissement automatique (chaque lecture est tracée), 403 et 404 sans oracle.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> sansOracle(vide: T, lire: suspend () -> T): T = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    vide
} catch (e: ErreurApi.Introuvable) {
    vide
}

// ---------- Personnel : mes élèves à aménagement ----------

@Composable
fun EcranElevesAmenages(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Élèves à aménagement")
        Chargeur("eleves-amenages", modele::sessionPerdue, { directe(sansOracle<List<EleveAmenage>>(emptyList()) { client.mesElevesAmenages() }) }) { liste, recharger ->
            if (liste.isEmpty()) Text("Aucun élève à aménagement.")
            val aOuvrir = InclusionIn10b.aOuvrir(liste)
            if (aOuvrir > 0) {
                Text(
                    if (aOuvrir == 1) "1 élève dont vous n'avez pas pris connaissance." else "$aOuvrir élèves dont vous n'avez pas pris connaissance.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            liste.forEach { e ->
                Ligne(
                    InclusionIn10b.nomComplet(e),
                    listOfNotNull(e.classe, e.mesures.joinToString(", ") { it.libelle }.ifBlank { null }).joinToString(" — ").ifBlank { null },
                    droite = if (e.lu) "Lu" else "À lire",
                )
                // L'ouverture vaut accusé de lecture : confirmation avant, liste mise à jour après (une touche, une lecture tracée).
                BoutonAmenagements(
                    modele, e.eleveId, InclusionIn10b.nomComplet(e),
                    libelle = if (e.lu) "Relire" else "Prendre connaissance",
                    apres = recharger,
                )
                HorizontalDivider()
            }
        }
    }
}

// ---------- Famille et élève : convocations ----------

@Composable
fun EcranMesConvocations(modele: AppModele) {
    val client = modele.client!!
    val langue = InclusionIn10b.langueDemandee(java.util.Locale.getDefault().language)
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Convocations")
        Chargeur("mes-convocations-${langue ?: "fr"}", modele::sessionPerdue, { directe(sansOracle<List<MaConvocation>>(emptyList()) { client.mesConvocations(langue) }) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune convocation.")
            liste.forEach { c -> Convocation(modele, c, langue) }
        }
    }
}

@Composable
private fun Convocation(modele: AppModele, c: MaConvocation, langue: String?) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Ligne(
            "${InclusionIn10b.libelleNature(c.nature)} — ${c.prenom} ${c.nom}",
            listOfNotNull(InclusionIn10b.quand(c, ::dateFr), c.lieu?.takeIf { it.isNotBlank() }).joinToString(" — "),
            droite = InclusionIn10b.libelleStatut(c.statut),
        )
        Text("Vous êtes convoqué en tant que : ${InclusionIn10b.libelleQualite(c.qualite)}", style = MaterialTheme.typography.bodySmall)
        // Texte traduit générique (sans donnée d'élève), uniquement dans la langue demandée, avec la mention de référence.
        InclusionIn10b.traductionAffichable(c, langue)?.let { m ->
            Text(m.texte, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.bodyMedium)
            Text(InclusionIn10b.MENTION_TRADUCTION, style = MaterialTheme.typography.bodySmall)
        }
        // Relevé codé d'une réunion diffusée : jamais le compte rendu.
        c.releve?.takeIf { it.isNotEmpty() }?.let { r ->
            Text("Décisions prises", style = MaterialTheme.typography.titleSmall)
            r.forEach { Text("• ${InclusionIn10b.libelleDecision(it)}") }
        }
        if (!c.accuseConvocation) {
            BoutonEnvoi(modele, "convocation-accuse-${c.reunionId}", "J'ai bien reçu la convocation", "convocation-accuse:${c.reunionId}", "Réception notée.") { k ->
                modele.client!!.accuserConvocation(c.reunionId, "convocation", k)
            }
        }
        if (c.releve != null && !c.accuseReleve) {
            BoutonEnvoi(modele, "releve-accuse-${c.reunionId}", "J'ai pris connaissance du relevé", "releve-accuse:${c.reunionId}", "Réception notée.") { k ->
                modele.client!!.accuserConvocation(c.reunionId, "releve", k)
            }
        }
        HorizontalDivider(Modifier.padding(top = 4.dp))
    }
}
