package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EngagementSortie
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Sorties
import fr.scolia.mobile.core.SortiesAutorisation
import fr.scolia.mobile.core.detailSortieFamille
import fr.scolia.mobile.core.engagementsSorties
import fr.scolia.mobile.core.lireEngagementSortie
import fr.scolia.mobile.core.opposerEngagementSortie
import fr.scolia.mobile.core.signerEngagementSortie
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Sorties : autorisations » (une ligne dans [RegistreEcrans]). */
val ecranSortiesAutorisation = EcranDeclare(SortiesAutorisation.MODULE) { m, _, _ -> EcranSortiesAutorisation(m) }

// « Sorties : autorisations » (socle 42, famille) : lire l'invitation d'une sortie pour son enfant, voir le détail, accepter ou
// refuser, ou signaler son désaccord avec l'autre responsable. Le serveur juge tout (titulaire, campagne, une seule décision) et
// ne révèle jamais la position de l'autre responsable. Rien en cache hors ligne.

@Composable
fun EcranSortiesAutorisation(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Autorisations de sortie")
        Chargeur("sorties-autorisations", modele::sessionPerdue, {
            Lecture(SortiesAutorisation.ordonner(modele.client!!.engagementsSorties()), false, System.currentTimeMillis())
        }) { l, recharger ->
            if (l.isEmpty()) Text(SortiesAutorisation.AUCUNE, Modifier.testTag("autorisations-vide"))
            l.forEach { CarteAutorisation(modele, it, recharger) }
        }
        Text(SortiesAutorisation.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

private enum class GesteSortie { ACCEPTER, REFUSER, OPPOSER }

@Composable
private fun CarteAutorisation(modele: AppModele, e: EngagementSortie, recharger: () -> Unit) {
    val portee = rememberCoroutineScope()
    val cle = "${e.sortieId}-${e.participantId}"
    var geste by remember(cle) { mutableStateOf<GesteSortie?>(null) }
    var envoi by remember(cle) { mutableStateOf(false) }
    var opposee by remember(cle) { mutableStateOf(false) }
    var message by remember(cle) { mutableStateOf<String?>(null) }
    var erreur by remember(cle) { mutableStateOf<String?>(null) }
    var detail by remember(cle) { mutableStateOf<List<String>?>(null) }
    var detailErreur by remember(cle) { mutableStateOf(false) }

    Titre(SortiesAutorisation.titre(e))
    Text(SortiesAutorisation.libelleDecision(e), Modifier.testTag("autorisation-etat-$cle"), style = MaterialTheme.typography.titleSmall)
    SortiesAutorisation.lignes(e).forEach { Text(it) }

    OutlinedButton(
        enabled = !envoi && detail == null,
        onClick = {
            portee.launch {
                try {
                    // L'ouverture de l'invitation est tracée par le serveur ; le détail est celui de « Sorties et voyages ».
                    modele.client!!.lireEngagementSortie(e)
                    detail = Sorties.lignesDetail(modele.client!!.detailSortieFamille(e.sortieId))
                } catch (x: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (x: kotlinx.coroutines.CancellationException) {
                    throw x
                } catch (x: Exception) {
                    detailErreur = true
                }
            }
        },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("autorisation-detail-$cle"),
    ) { Text("Voir le détail de la sortie") }
    detail?.forEach { Text(it) }
    if (detailErreur && detail == null) Text(SortiesAutorisation.DETAIL_INDISPONIBLE)

    MessageErreur(erreur)
    message?.let { Text(it, Modifier.testTag("autorisation-message-$cle")) }

    if (SortiesAutorisation.aSigner(e) && !opposee) {
        Button(
            enabled = !envoi, onClick = { geste = GesteSortie.ACCEPTER },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("autorisation-accepter-$cle"),
        ) { Text("J'accepte") }
        OutlinedButton(
            enabled = !envoi, onClick = { geste = GesteSortie.REFUSER },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("autorisation-refuser-$cle"),
        ) { Text("Je refuse") }
        OutlinedButton(
            enabled = !envoi, onClick = { geste = GesteSortie.OPPOSER },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("autorisation-opposer-$cle"),
        ) { Text("Je m'oppose à cette sortie") }
    }
    HorizontalDivider()

    geste?.let { g ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) geste = null },
            title = { Text(if (g == GesteSortie.OPPOSER) "S'opposer à la sortie ?" else if (g == GesteSortie.ACCEPTER) "Accepter la sortie ?" else "Refuser la sortie ?") },
            text = {
                Text(
                    if (g == GesteSortie.OPPOSER) "${e.enfantPrenom} : ${SortiesAutorisation.NOTE_OPPOSITION}"
                    else SortiesAutorisation.questionSignature(e, if (g == GesteSortie.ACCEPTER) SortiesAutorisation.ACCEPTER else SortiesAutorisation.REFUSER),
                )
            },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("autorisation-confirmer"), onClick = {
                    envoi = true
                    erreur = null
                    message = null
                    portee.launch {
                        try {
                            when (g) {
                                GesteSortie.OPPOSER -> {
                                    modele.cles.executer(SortiesAutorisation.intention("opposer", e)) { k -> modele.client!!.opposerEngagementSortie(e, k) }
                                    message = SortiesAutorisation.OPPOSE
                                    opposee = true
                                }
                                else -> {
                                    val decision = if (g == GesteSortie.ACCEPTER) SortiesAutorisation.ACCEPTER else SortiesAutorisation.REFUSER
                                    modele.cles.executer(SortiesAutorisation.intention(decision, e)) { k -> modele.client!!.signerEngagementSortie(e, decision, k) }
                                    message = SortiesAutorisation.messageSucces(decision)
                                }
                            }
                            recharger()
                        } catch (x: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (x: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(x.message)
                        } catch (x: kotlinx.coroutines.CancellationException) {
                            throw x
                        } catch (x: Exception) {
                            erreur = if (g == GesteSortie.OPPOSER) SortiesAutorisation.ECHEC_OPPOSITION else x.message ?: "L'opération n'a pas abouti."
                            // Le prix ou la campagne a pu changer : la carte se relit, le message dit pourquoi.
                            if (g != GesteSortie.OPPOSER) recharger()
                        } finally {
                            envoi = false
                            geste = null
                        }
                    }
                }) { Text(if (g == GesteSortie.OPPOSER) "Confirmer mon opposition" else "Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { geste = null }) { Text("Retour") } },
        )
    }
}
