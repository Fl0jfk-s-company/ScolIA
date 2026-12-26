package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheRentreeMobile
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ReponseSectionSaisie
import fr.scolia.mobile.core.envoyerFicheRentree
import fr.scolia.mobile.core.mesFichesRentree
import fr.scolia.mobile.core.repondreSectionFiche
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Fiche de rentrée » (une ligne dans [RegistreEcrans]). */
val ecranFicheRentree = EcranDeclare(FicheRentreeMobile.MODULE) { m, _, _ -> EcranFicheRentree(m) }

// « Fiche de rentrée » (socle 4, A8, famille) : pour chaque section, « rien n'a changé » en un geste ou « ça a changé » avec une remarque,
// puis envoi de la fiche. Le serveur décide de tout et revérifie l'envoi. Données personnelles : jamais en cache hors ligne.

private data class Correction(val ficheId: String, val section: String)

@Composable
fun EcranFicheRentree(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var correction by remember { mutableStateOf<Correction?>(null) }
    var texte by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    val succes = setOf(FicheRentreeMobile.REPONSE_ENREGISTREE, FicheRentreeMobile.ENVOYEE)

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Fiche de rentrée")
        Chargeur("fiche-rentree", modele::sessionPerdue, {
            Lecture(FicheRentreeMobile.trier(modele.client!!.mesFichesRentree()), false, System.currentTimeMillis())
        }) { fiches, recharger ->
            fun agir(ok: String, action: suspend () -> Unit) {
                envoi = true
                portee.launch {
                    message = null
                    try {
                        action()
                        message = ok
                        correction = null
                        recharger()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        correction = null
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        message = e.message ?: "L'opération n'a pas abouti."
                    } finally {
                        // Après un échec, la correction reste ouverte avec son texte : rien n'est à réécrire.
                        envoi = false
                    }
                }
            }

            MessageErreur(message?.takeIf { it !in succes })
            message?.takeIf { it in succes }?.let { Text(it, Modifier.testTag("fiche-succes")) }
            if (fiches.isEmpty()) Text(FicheRentreeMobile.AUCUNE, Modifier.testTag("fiche-vide"))
            fiches.forEach { f ->
                val editable = FicheRentreeMobile.modifiable(f)
                Card(Modifier.fillMaxWidth().testTag("fiche-${f.id}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text("Rentrée ${f.anneeScolaire}", style = MaterialTheme.typography.titleMedium)
                        Text("Pour : ${FicheRentreeMobile.libelleEnfants(f.enfants)}. État : ${FicheRentreeMobile.libelleEtat(f.etat)}.")
                        f.message?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                        f.sections.forEach { s ->
                            HorizontalDivider()
                            Text(FicheRentreeMobile.libelleSection(s.section), style = MaterialTheme.typography.titleSmall)
                            Text(FicheRentreeMobile.resumeSection(s), style = MaterialTheme.typography.bodyMedium)
                            if (editable) {
                                OutlinedButton(
                                    enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fiche-inchange-${f.id}-${s.section}"),
                                    onClick = {
                                        agir(FicheRentreeMobile.REPONSE_ENREGISTREE) {
                                            modele.cles.executer(FicheRentreeMobile.intentionRepondre(f.id, s.section, FicheRentreeMobile.INCHANGE), FicheRentreeMobile.familleRepondre(f.id, s.section)) { k ->
                                                modele.client!!.repondreSectionFiche(f.id, s.section, FicheRentreeMobile.INCHANGE, k)
                                            }
                                        }
                                    },
                                ) { Text("Rien n'a changé") }
                                OutlinedButton(
                                    enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fiche-change-${f.id}-${s.section}"),
                                    onClick = { message = null; texte = s.remarque.orEmpty(); correction = Correction(f.id, s.section) },
                                ) { Text("Ça a changé") }
                            }
                        }
                        if (editable) {
                            HorizontalDivider()
                            Text(FicheRentreeMobile.resumeRestant(f), style = MaterialTheme.typography.bodyMedium)
                            Button(
                                enabled = !envoi && FicheRentreeMobile.peutEnvoyer(f),
                                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("fiche-envoyer-${f.id}"),
                                onClick = {
                                    agir(FicheRentreeMobile.ENVOYEE) {
                                        modele.cles.executer(FicheRentreeMobile.intention("envoyer", f.id)) { k -> modele.client!!.envoyerFicheRentree(f.id, k) }
                                    }
                                },
                            ) { Text("Envoyer la fiche") }
                        }
                    }
                }
            }

            correction?.let { c ->
                val saisie = FicheRentreeMobile.modifie(texte)
                AlertDialog(
                    properties = DIALOGUE_SECURISE,
                    onDismissRequest = { if (!envoi) correction = null },
                    title = { Text(FicheRentreeMobile.libelleSection(c.section)) },
                    text = {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedTextField(
                                texte, { texte = it }, label = { Text("Qu'est-ce qui a changé ?") },
                                supportingText = { Text(FicheRentreeMobile.AIDE_CHANGE) }, minLines = 3,
                                modifier = Modifier.fillMaxWidth().testTag("fiche-remarque"),
                            )
                            MessageErreur(message?.takeIf { it !in succes })
                        }
                    },
                    confirmButton = {
                        TextButton(enabled = !envoi && saisie != null, modifier = Modifier.testTag("fiche-enregistrer"), onClick = {
                            saisie?.let { corps ->
                                agir(FicheRentreeMobile.REPONSE_ENREGISTREE) {
                                    modele.cles.executer(FicheRentreeMobile.intentionRepondre(c.ficheId, c.section, corps), FicheRentreeMobile.familleRepondre(c.ficheId, c.section)) { k ->
                                        modele.client!!.repondreSectionFiche(c.ficheId, c.section, corps, k)
                                    }
                                }
                            }
                        }) { Text("Enregistrer") }
                    },
                    dismissButton = { TextButton(enabled = !envoi, onClick = { correction = null }) { Text("Retour") } },
                )
            }
        }
    }
}
