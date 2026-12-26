package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.BourseCrous
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MonDossierBourse
import fr.scolia.mobile.core.designerDestinataireBourse
import fr.scolia.mobile.core.monDossierBourse
import fr.scolia.mobile.core.observerListeCrous
import fr.scolia.mobile.core.repondreJustificatifBourse
import fr.scolia.mobile.core.retirerDestinataireBourse
import kotlinx.coroutines.launch

/** Section « Ma bourse : assiduité » de l'étudiant : rien n'est affiché à qui n'est pas concerné. Aucun cache hors ligne. */
@Composable
fun SectionMaBourse(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }

    fun ecrire(action: suspend () -> Unit) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                action()
                version++
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.HorsLigne) {
                erreur = "Pas de connexion : rien n'a été envoyé."
            } catch (e: Exception) {
                erreur = e.message ?: "Action impossible."
            } finally {
                envoi = false
            }
        }
    }

    Chargeur("ma-bourse#$version", modele::sessionPerdue, {
        val d = try {
            client.monDossierBourse()
        } catch (e: ErreurApi.Interdit) {
            MonDossierBourse()
        } catch (e: ErreurApi.Introuvable) {
            MonDossierBourse()
        }
        Lecture(d, false, System.currentTimeMillis())
    }) { d, _ ->
        if (d.vide) return@Chargeur
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Ma bourse : assiduité", style = MaterialTheme.typography.titleSmall)
            MessageErreur(erreur)
            d.demandes.forEach { demande ->
                Ligne("Justificatif à rendre avant le ${dateFr(demande.echeance)}", demande.reponseTexte, droite = BourseCrous.libelleDemande(demande))
                if (demande.issue == null && !demande.repondue) {
                    Reponse("Votre réponse", envoi) { texte -> ecrire { client.repondreJustificatifBourse(demande.id, texte) } }
                }
            }
            d.informations.forEach { i ->
                Ligne(
                    "Liste CROUS : ${BourseCrous.libelleNature(i.nature)} du ${dateFr(i.dateFait)}",
                    i.observation ?: "Observations attendues jusqu'au ${dateFr(i.repondreAvant)}",
                    droite = if (i.listeSignee) "Liste signée" else null,
                )
                if (i.observation == null && !i.listeSignee) {
                    Reponse("Vos observations", envoi) { texte -> ecrire { client.observerListeCrous(i.id, texte) } }
                }
            }
            if (d.majeur && d.personnes.isNotEmpty()) {
                Text("Qui d'autre est prévenu (vous êtes seul destinataire par défaut)", style = MaterialTheme.typography.titleSmall)
                d.personnes.forEach { p ->
                    val designation = p.designationId
                    Ligne(p.nom, if (designation == null) null else "Prévenu aussi")
                    OutlinedButton(
                        enabled = !envoi,
                        onClick = {
                            ecrire {
                                if (designation == null) client.designerDestinataireBourse(p.userId)
                                else client.retirerDestinataireBourse(designation)
                            }
                        },
                    ) { Text(if (designation == null) "Désigner" else "Retirer") }
                }
            }
        }
    }
}

@Composable
private fun Reponse(libelle: String, envoi: Boolean, envoyer: (String) -> Unit) {
    var texte by remember { mutableStateOf("") }
    OutlinedTextField(value = texte, onValueChange = { texte = it.take(2000) }, label = { Text(libelle) }, modifier = Modifier.fillMaxWidth())
    Button(enabled = !envoi && texte.isNotBlank(), onClick = { envoyer(texte.trim()) }) { Text("Envoyer (une seule réponse)") }
}
