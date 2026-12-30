package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.MaPeriodePaie
import fr.scolia.mobile.core.MaVariablePaie
import fr.scolia.mobile.core.PaieVariables
import fr.scolia.mobile.core.paieContester
import fr.scolia.mobile.core.paieMesPeriodes
import fr.scolia.mobile.core.paieMesVariables
import kotlinx.coroutines.launch
import java.util.UUID

/** Ce que l'écran sait de « Mes variables de paie » : chargement, pas de dossier, une erreur, ou les périodes. */
private sealed interface EtatVariables {
    data object Chargement : EtatVariables
    data object SansDossier : EtatVariables
    data class Erreur(val message: String) : EtatVariables
    data class Periodes(val liste: List<MaPeriodePaie>) : EtatVariables
}

/**
 * « Mes variables de paie » dans « Mon compte » (socle 49, RH-M1) : les éléments variables du mois qui me concernent, et la
 * contestation d'une variable tant que le mois est ouvert. Réservé au personnel ; quelqu'un sans dossier RH ne voit rien
 * de la section. Jamais mis en cache hors ligne (données de paie). Aucune rémunération n'est affichée.
 */
@Composable
fun SectionMesVariablesPaie(modele: AppModele) {
    val client = modele.client ?: return
    var etat by remember { mutableStateOf<EtatVariables>(EtatVariables.Chargement) }
    LaunchedEffect(client) {
        etat = try {
            EtatVariables.Periodes(client.paieMesPeriodes())
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
            EtatVariables.Chargement
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
            EtatVariables.Erreur(e.message ?: "Mise à jour requise.")
        } catch (e: ErreurApi.Introuvable) {
            EtatVariables.SansDossier
        } catch (e: ErreurApi.Interdit) {
            EtatVariables.SansDossier
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            EtatVariables.Erreur(e.message ?: "Chargement impossible.")
        }
    }
    when (val e = etat) {
        EtatVariables.Chargement, EtatVariables.SansDossier -> Unit
        is EtatVariables.Erreur -> Column(Modifier.testTag("mes-variables-paie")) {
            Titre("Mes variables de paie")
            MessageErreur(e.message)
        }
        is EtatVariables.Periodes -> Column(Modifier.testTag("mes-variables-paie"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Titre("Mes variables de paie")
            if (e.liste.isEmpty()) {
                Text(PaieVariables.AUCUNE_VARIABLE, style = MaterialTheme.typography.bodySmall)
            }
            e.liste.take(3).forEach { p -> MoisVariables(modele, p) }
        }
    }
}

@Composable
private fun MoisVariables(modele: AppModele, periode: MaPeriodePaie) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var rechargement by remember { mutableIntStateOf(0) }
    var variables by remember { mutableStateOf<List<MaVariablePaie>?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var contestee by remember { mutableStateOf<MaVariablePaie?>(null) }
    var motif by remember { mutableStateOf("") }
    var cle by remember { mutableStateOf(UUID.randomUUID().toString()) }
    var occupe by remember { mutableStateOf(false) }
    var confirmation by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(client, periode.id, rechargement) {
        try {
            variables = client.paieMesVariables(periode.id)
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message ?: "Chargement impossible."
        }
    }
    Text(
        "${PaieVariables.moisEnLettres(periode.mois)} · ${PaieVariables.libelleEtatPeriode(periode.etat)}",
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.padding(top = 8.dp).semantics { heading() },
    )
    MessageErreur(erreur)
    confirmation?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    if (periode.etat != "ouverte") {
        Text(PaieVariables.MOIS_ARRETE, style = MaterialTheme.typography.bodySmall)
    }
    val c = contestee
    if (c != null) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.testTag("contester-variable")) {
            Text("Contester : ${PaieVariables.titre(c)}", style = MaterialTheme.typography.titleSmall)
            Text(PaieVariables.AIDE_CONTESTATION, style = MaterialTheme.typography.bodySmall)
            OutlinedTextField(
                motif,
                { motif = it.take(300) },
                label = { Text("Motif de la contestation") },
                minLines = 2,
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                onClick = {
                    occupe = true
                    portee.launch {
                        try {
                            client.paieContester(c.id, motif, cle)
                            contestee = null
                            motif = ""
                            cle = UUID.randomUUID().toString()
                            confirmation = PaieVariables.CONTESTATION_ENVOYEE
                            erreur = null
                            rechargement++
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message ?: "Envoi impossible."
                        } finally {
                            occupe = false
                        }
                    }
                },
                enabled = PaieVariables.motifValide(motif) && !occupe,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text("Envoyer la contestation") }
            OutlinedButton(
                onClick = { contestee = null; motif = "" },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text("Renoncer") }
        }
    }
    val l = variables
    if (l != null && l.isEmpty()) {
        Text(PaieVariables.AUCUNE_VARIABLE, style = MaterialTheme.typography.bodySmall)
    }
    l?.forEach { v ->
        val contestable = PaieVariables.contestable(periode, v)
        Ligne(
            PaieVariables.titre(v),
            "${PaieVariables.phraseQuantite(v.unite, v.quantite)} · ${PaieVariables.libelleSource(v.sourceType)}",
            PaieVariables.libelleEtatVariable(v.etat),
            modifier = if (contestable) Modifier.clickable(role = Role.Button, onClickLabel = "Contester cette variable") { contestee = v } else Modifier,
        )
    }
}
