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
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.CandidatureBts
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MonBts
import fr.scolia.mobile.core.PostbacBts
import fr.scolia.mobile.core.monBts

// Mon BTS (socle 51, PBA3-b), lecture seule : modes d'évaluation, dates de CCF à venir (jamais une note), bénéfices, crédits décidés,
// attestations et stages. Aucune décision ici : tout ce qui écrit reste sur le web (D-003). 403 et 404 sans oracle.

private val VIDE = MonBts(eleveId = "")

private suspend fun lire(client: fr.scolia.mobile.core.ApiClient): Lecture<MonBts> {
    val v = try {
        client.monBts()
    } catch (e: ErreurApi.Interdit) {
        VIDE
    } catch (e: ErreurApi.Introuvable) {
        VIDE
    }
    return Lecture(v, false, System.currentTimeMillis())
}

val ecranPostbacBts = EcranDeclare(PostbacBts.MODULE) { m, _, _ -> EcranPostbacBts(m) }

@Composable
fun EcranPostbacBts(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon BTS")
        Chargeur("postbac-bts-moi", modele::sessionPerdue, { lire(client) }) { v, _ ->
            if (v.candidatures.isEmpty()) Text("Aucun BTS à afficher.")
            v.candidatures.forEach { c -> UneCandidature(c) }
            if (v.benefices.isNotEmpty()) {
                Text("Bénéfices d'épreuve", style = MaterialTheme.typography.titleSmall)
                v.benefices.forEach { b -> Ligne(PostbacBts.libelleBenefice(b), null) }
            }
            if (v.attestations.isNotEmpty()) {
                Text("Attestations de crédits", style = MaterialTheme.typography.titleSmall)
                v.attestations.forEach { a ->
                    Ligne("Délivrée le ${dateFr(a.delivreeLe)}", PostbacBts.libelleAttestation(a, dateFr(a.conseilConsulteLe)))
                }
                Text("Le PDF de l'attestation se télécharge sur le web.", style = MaterialTheme.typography.bodySmall)
            }
            if (v.stages.isNotEmpty()) {
                Text("Stages", style = MaterialTheme.typography.titleSmall)
                v.stages.forEach { s -> Ligne(s.libelle, "du ${dateFr(s.du)} au ${dateFr(s.au)}") }
            }
        }
    }
}

@Composable
private fun UneCandidature(c: CandidatureBts) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Ligne(c.libelle, "Session ${c.session} — ${c.voie}", droite = c.specialiteCode)
        if (c.modes.isNotEmpty()) {
            Text("Mode d'évaluation par épreuve", style = MaterialTheme.typography.titleSmall)
            c.modes.forEach { m -> Ligne("Épreuve ${m.epreuveCode}", m.motif?.takeIf { it.isNotBlank() }, droite = PostbacBts.libelleMode(m.mode)) }
        }
        if (c.ccfAVenir.isNotEmpty()) {
            Text("Prochains CCF (dates seulement)", style = MaterialTheme.typography.titleSmall)
            c.ccfAVenir.forEach { f -> Ligne(f.libelle, null, droite = dateFr(f.prevueLe)) }
        }
        Text("Crédits : ${PostbacBts.totalCredits(c)}", style = MaterialTheme.typography.titleSmall)
        c.credits.forEach { k -> Ligne("${k.libelle} (${k.uniteCode})", PostbacBts.etatCredit(k), droite = PostbacBts.credits(k.credits)) }
        HorizontalDivider(Modifier.padding(top = 4.dp))
    }
}
