package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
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
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.PaiDeLEleve
import fr.scolia.mobile.core.SignaturesFamille
import fr.scolia.mobile.core.VersionDuPai
import fr.scolia.mobile.core.signerCarnet
import fr.scolia.mobile.core.signerPai
import kotlinx.coroutines.launch

// Signatures de la famille (ou de l'élève majeur) : PAI et carnet de correspondance. Le serveur juge tout ; l'écran montre ce que la
// signature engage, demande confirmation, garde la boîte ouverte avec l'erreur en cas d'échec.

/** Bouton « Signer cette version » sous la version à signer d'un PAI ; rien si la personne n'a rien à signer. */
@Composable
fun SignerPai(modele: AppModele, pai: PaiDeLEleve, version: VersionDuPai, recharger: () -> Unit) {
    val partie = SignaturesFamille.partieASigner(pai, version) ?: return
    val portee = rememberCoroutineScope()
    var ouvert by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var signe by remember { mutableStateOf(false) }

    if (signe) Text(SignaturesFamille.SIGNE_PAI, Modifier.testTag("pai-signe"))
    Button(enabled = !envoi && !signe, onClick = { erreur = null; ouvert = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("pai-signer")) { Text("Signer cette version") }
    if (ouvert) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) ouvert = false },
            title = { Text("Signer la version ${version.version} du PAI ?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    SignaturesFamille.resume(version).forEach { Text("• $it") }
                    Text(SignaturesFamille.MENTION_PAI, style = MaterialTheme.typography.bodySmall)
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("pai-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            modele.cles.executer(SignaturesFamille.intentionPai(pai, version, partie), SignaturesFamille.famillePai(pai)) { k ->
                                modele.client!!.signerPai(pai, version, partie, k)
                            }
                            signe = true
                            ouvert = false
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message ?: "La signature n'a pas abouti."
                        } finally {
                            envoi = false
                        }
                    }
                }) { Text("Signer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { ouvert = false }) { Text("Retour") } },
        )
    }
}

/** Bouton « Signer » d'une ligne du carnet de correspondance. */
@Composable
fun SignerCarnet(modele: AppModele, entreeId: String, titre: String, recharger: () -> Unit) {
    val portee = rememberCoroutineScope()
    var ouvert by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }

    Button(enabled = !envoi, onClick = { erreur = null; ouvert = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("carnet-signer-$entreeId")) { Text("Signer") }
    if (ouvert) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) ouvert = false },
            title = { Text("Signer le carnet ?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(titre)
                    Text("Votre signature indique que vous avez pris connaissance de ce mot.", style = MaterialTheme.typography.bodySmall)
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("carnet-confirmer"), onClick = {
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            modele.cles.executer(SignaturesFamille.intentionCarnet(entreeId)) { k -> modele.client!!.signerCarnet(entreeId, k) }
                            ouvert = false
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message ?: "La signature n'a pas abouti."
                        } finally {
                            envoi = false
                        }
                    }
                }) { Text("Signer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { ouvert = false }) { Text("Retour") } },
        )
    }
}
