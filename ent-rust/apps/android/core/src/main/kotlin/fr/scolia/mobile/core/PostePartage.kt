package fr.scolia.mobile.core

/** MB12 : appareil partagé entre agents. Le serveur raccourcit la session courante. */
suspend fun ApiClient.passerEnPostePartage() {
    postSansReponse("/auth/poste-partage")
}
