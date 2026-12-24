package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import fr.scolia.mobile.core.DossierReinscription
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Reinscription
import fr.scolia.mobile.core.annoncerDepart
import fr.scolia.mobile.core.annulerDepart
import fr.scolia.mobile.core.confirmerReinscription
import fr.scolia.mobile.core.reinscriptions
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Réinscription » (une ligne dans [RegistreEcrans]). */
val ecranReinscription = EcranDeclare(Reinscription.MODULE) { m, _, _ -> EcranReinscription(m) }

private sealed interface GesteReinscription {
    data class Confirmer(val dossier: DossierReinscription) : GesteReinscription
    data class Depart(val dossier: DossierReinscription) : GesteReinscription
}

/**
 * Réinscription (inscriptions, socle 3) : le responsable confirme la réinscription de chaque enfant (régime au choix) ou
 * annonce son départ, chaque geste après confirmation. Les pièces, la banque et le mandat se font sur le web.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EcranReinscription(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var geste by remember { mutableStateOf<GesteReinscription?>(null) }
    var regime by remember { mutableStateOf<String?>(null) }
    var motif by remember { mutableStateOf("") }
    var date by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    var retour by remember { mutableStateOf<DossierReinscription?>(null) }
    val portee = rememberCoroutineScope()

    fun fermer() { geste = null; regime = null; motif = ""; date = ""; tente = false; erreur = null }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Réinscription")
        resultat?.let { Text(it, modifier = Modifier.testTag("reinscription-resultat")) }
        Chargeur(version, modele::sessionPerdue, { Lecture(client.reinscriptions(), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune réinscription à faire pour le moment.")
            liste.forEach { d ->
                Column(Modifier.fillMaxWidth().testTag("reinscription-${d.id}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(Reinscription.titre(d), style = MaterialTheme.typography.titleMedium)
                    Text(Reinscription.detail(d), style = MaterialTheme.typography.bodyMedium)
                    Reinscription.echeance(d)?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                    d.fermeture?.motifPublic?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
                    d.decisionMotif?.takeIf { it.isNotBlank() }?.let { Text("Motif : $it", style = MaterialTheme.typography.bodySmall) }
                    val pieces = Reinscription.piecesAttendues(d)
                    if (pieces.isNotEmpty()) {
                        Text("Pièces à déposer sur le site de l'établissement :", style = MaterialTheme.typography.bodySmall)
                        pieces.forEach { Text("• $it", style = MaterialTheme.typography.bodySmall) }
                    }
                    if (Reinscription.peutConfirmer(d)) {
                        Button(onClick = { geste = GesteReinscription.Confirmer(d); erreur = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("reinscription-confirmer-${d.id}")) { Text("Confirmer la réinscription") }
                    }
                    if (Reinscription.peutAnnoncerDepart(d)) {
                        OutlinedButton(onClick = { geste = GesteReinscription.Depart(d); erreur = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("reinscription-depart-${d.id}")) { Text("Annoncer un départ") }
                    }
                    if (Reinscription.peutAnnulerDepart(d)) {
                        OutlinedButton(onClick = { retour = d; erreur = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("reinscription-retour-${d.id}")) { Text("Finalement, mon enfant reste") }
                    }
                }
                HorizontalDivider()
            }
        }
    }

    retour?.let { d ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) retour = null },
            title = { Text("Annuler l'annonce de départ ?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(Reinscription.confirmationRetour(d))
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.heightIn(min = 48.dp).testTag("reinscription-retour-valider"),
                    onClick = {
                        envoi = true
                        erreur = null
                        portee.launch {
                            try {
                                modele.cles.executer("reinscription-retour:${d.id}") { k -> client.annulerDepart(d.id, k) }
                                resultat = Reinscription.resultatRetour(d)
                                retour = null
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = Reinscription.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                erreur = e.message ?: "Le geste n'a pas pu être enregistré."
                            } finally {
                                envoi = false
                            }
                        }
                    },
                ) { Text("Annuler l'annonce") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { retour = null }) { Text("Retour") } },
        )
    }

    val en = geste
    if (en != null) {
        val confirmer = en is GesteReinscription.Confirmer
        val dossier = when (en) { is GesteReinscription.Confirmer -> en.dossier; is GesteReinscription.Depart -> en.dossier }
        val erreurMotif = Reinscription.erreurMotif(motif)
        val erreurDate = Reinscription.erreurDate(date)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) fermer() },
            title = { Text(if (confirmer) "Confirmer la réinscription" else "Annoncer un départ") },
            text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (confirmer) {
                        Text("Régime pour la prochaine année", style = MaterialTheme.typography.labelMedium)
                        Reinscription.REGIMES.forEach { (code, libelle) ->
                            FilterChip(selected = regime == code, onClick = { regime = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("regime-${code ?: "actuel"}"))
                        }
                        Text(Reinscription.confirmation(dossier, regime))
                    } else {
                        OutlinedTextField(
                            motif, { motif = it.take(Reinscription.MOTIF_MAX + 1) },
                            label = { Text("Motif du départ") },
                            supportingText = { Text(if (tente) erreurMotif ?: "" else "${motif.trim().length}/${Reinscription.MOTIF_MAX}") },
                            isError = tente && erreurMotif != null,
                            modifier = Modifier.fillMaxWidth().testTag("depart-motif"),
                        )
                        OutlinedTextField(
                            date, { date = it },
                            label = { Text("Date de départ (facultatif)") },
                            supportingText = { Text(if (tente) erreurDate ?: "" else "jj/mm/aaaa") },
                            isError = tente && erreurDate != null,
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth().testTag("depart-date"),
                        )
                        Text(Reinscription.confirmationDepart(dossier), style = MaterialTheme.typography.bodySmall)
                    }
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.heightIn(min = 48.dp).testTag("reinscription-valider"),
                    onClick = {
                        tente = true
                        val corps = if (confirmer) null else (Reinscription.corpsDepart(motif, date) ?: return@TextButton)
                        envoi = true
                        erreur = null
                        portee.launch {
                            try {
                                val r = if (confirmer) {
                                    modele.cles.executer(Reinscription.intentionConfirmer(dossier.id, regime)) { k -> client.confirmerReinscription(dossier.id, regime, k) }
                                } else {
                                    modele.cles.executer(Reinscription.intentionDepart(corps!!, dossier.id)) { k -> client.annoncerDepart(dossier.id, corps!!, k) }
                                }
                                resultat = if (confirmer) Reinscription.resultatConfirme(r) else Reinscription.resultatDepart(r)
                                fermer()
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = Reinscription.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                erreur = e.message ?: "Le geste n'a pas pu être enregistré."
                            } finally {
                                envoi = false
                            }
                        }
                    },
                ) { Text(if (confirmer) "Confirmer" else "Annoncer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { fermer() }) { Text("Annuler") } },
        )
    }
}
