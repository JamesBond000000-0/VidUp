using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Drexel.VidUp.Business;
using Drexel.VidUp.Json.Content;
using Drexel.VidUp.Utils;
using Drexel.VidUp.Youtube.Http;

namespace Drexel.VidUp.Youtube.AuthenticationService
{
    //based on: https://github.com/googlesamples/oauth-apps-for-windows/blob/master/OAuthDesktopApp/OAuthDesktopApp/MainWindow.xaml.cs
    public static class YoutubeAuthentication
    {
        private static string authorizationEndpoint = "https://accounts.google.com/o/oauth2/v2/auth";
        private static string tokenEndpoint = "https://www.googleapis.com/oauth2/v4/token";

        private static string scopes = "https://www.googleapis.com/auth/youtube";

        private static HttpClient client;

        static YoutubeAuthentication()
        {
            YoutubeAuthentication.client = new HttpClient();
            YoutubeAuthentication.client.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("text/html"));
            YoutubeAuthentication.client.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("application/xhtml+xml"));
            YoutubeAuthentication.client.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("application/xml", 0.9));
            YoutubeAuthentication.client.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("*/*", 0.8));
        }

        //get access token from API
        //Callers that can be cancelled (upload stop, C-1) pass their token so the
        //request aborts promptly instead of only at the HTTP client timeout.
        public static async Task<AccessToken> GetNewAccessTokenAsync(YoutubeAccount youtubeAccount, CancellationToken cancellationToken = default)
        {
            Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: Start.");

            try
            {
                Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: Getting refresh token.");
                //check for refresh token, if not there, get it

                if (!youtubeAccount.IsAuthenticated)
                {
                    Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: No refresh token for account found.");
                    throw new ArgumentException("RefreshToken must not be null. Sign in first.");
                }

                string refreshToken = youtubeAccount.ActiveRefreshToken;
                Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: Requesting access token.");

                string clientId = Credentials.ClientId;
                string clientSecret = Credentials.ClientSecret;

                if (Settings.Instance.UserSettings.UseCustomYouTubeApiCredentials)
                {
                    clientId = Settings.Instance.UserSettings.ClientId;
                    clientSecret = Settings.Instance.UserSettings.ClientSecret;
                }

                //here we should have the refresh token
                //builds the request (FormUrlEncodedContent url-encodes the values,
                //the refresh token and the client secret must not be sent raw, BUG-10)
                using (FormUrlEncodedContent formContent = new FormUrlEncodedContent(new[]
                {
                    new KeyValuePair<string, string>("refresh_token", refreshToken),
                    new KeyValuePair<string, string>("client_id", clientId),
                    new KeyValuePair<string, string>("client_secret", clientSecret),
                    new KeyValuePair<string, string>("grant_type", "refresh_token")
                }))
                {
                    using (HttpResponseMessage resposneMessage = await YoutubeAuthentication.client.PostAsync(YoutubeAuthentication.tokenEndpoint, formContent, cancellationToken).ConfigureAwait(false))
                    {
                        string content = await resposneMessage.Content.ReadAsStringAsync(cancellationToken).ConfigureAwait(false);
                        if (!resposneMessage.IsSuccessStatusCode)
                        {
                            throw new HttpStatusException(resposneMessage.ReasonPhrase, (int)resposneMessage.StatusCode, content);
                        }

                        AccessToken accessToken = TokenResponseParser.ParseAccessTokenResponse(content);

                        Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: End.");
                        return accessToken;
                    }
                }
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                //user-initiated cancellation must not be wrapped as an auth error (C-1)
                Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: End, cancelled.");
                throw;
            }
            catch (HttpStatusException e)
            {
                Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: HttpResponseMessage unexpected status code: {e.StatusCode} {e.Message} with content '{e.Content}'.");
                Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: End.");
                throw new AuthenticationException($"Error on getting access token.", e, true);
            }
            catch (Exception e)
            {
                Tracer.Write($"YoutubeAuthentication.GetNewAccessTokenAsync: End, Unexpected Exception: {e.ToString()}.");
                throw new AuthenticationException($"Error on getting access token.", e, false);
            }
        }

        //initial authentication, get refresh token from API
        public static async Task SetRefreshTokenOnYoutubeAccountAsync(YoutubeAccount youtubeAccount)
        {
            Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Start.");
            // Generates state and PKCE values.

            try
            {
                string state = YoutubeAuthentication.randomDataBase64url(32);
                string codeVerifier = YoutubeAuthentication.randomDataBase64url(32);
                string codeChallenge = YoutubeAuthentication.base64urlencodeNoPadding(YoutubeAuthentication.sha256(codeVerifier));
                const string codeChallengeMethod = "S256";

                // Creates a redirect URI using an available port on the loopback address.
                string redirectUri = $"http://{IPAddress.Loopback}:{YoutubeAuthentication.getRandomUnusedPort()}/";

                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Starting http server.");
                // Creates an HttpListener to listen for requests on that redirect URI.
                // The using releases the port on every path, previously the listener
                // stayed open when an exception occurred before Stop() (BUG-10).
                using (HttpListener http = new HttpListener())
                {
                http.Prefixes.Add(redirectUri);
                http.Start();

                string clientId = Credentials.ClientId;
                string clientSecret = Credentials.ClientSecret;

                if (Settings.Instance.UserSettings.UseCustomYouTubeApiCredentials)
                {
                    clientId = Settings.Instance.UserSettings.ClientId;
                    clientSecret = Settings.Instance.UserSettings.ClientSecret;
                }

                // Creates the OAuth 2.0 authorization request. access_type=offline
                // (and forcing the consent screen) makes Google return a refresh
                // token also on re-sign-in, without it the token response contains
                // none and the sign-in dead-ended (BUG-10).
                string authorizationRequest = $"{YoutubeAuthentication.authorizationEndpoint}?response_type=code&scope={Uri.EscapeDataString(YoutubeAuthentication.scopes)}&redirect_uri={Uri.EscapeDataString(redirectUri)}&client_id={clientId}&state={state}&code_challenge={codeChallenge}&code_challenge_method={codeChallengeMethod}&access_type=offline&prompt=consent";

                ProcessStartInfo processStartInfo = new ProcessStartInfo(authorizationRequest)
                {
                    UseShellExecute = true,
                    Verb = "open"
                };

                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Opening browser.");
                // Opens request in the browser.
                Process.Start(processStartInfo);
                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Waiting for user input.");
                // Waits for the OAuth authorization response, but not forever:
                // closing the browser without signing in must not hang the app (BUG-10).
                HttpListenerContext context;
                using (CancellationTokenSource waitTimeout = new CancellationTokenSource(TimeSpan.FromMinutes(10)))
                {
                    try
                    {
                        context = await http.GetContextAsync().WaitAsync(waitTimeout.Token).ConfigureAwait(false);
                    }
                    catch (OperationCanceledException)
                    {
                        Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Timed out waiting for the sign-in response.");
                        Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End.");
                        throw new AuthenticationException("Timed out waiting for the sign-in response.", true);
                    }
                }

                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Sending response.");
                // Sends an HTTP response to the browser.
                HttpListenerResponse response = context.Response;
                string responseString = "<html><head><meta http-equiv='refresh' content='10;url=https://google.com'></head><body>Please return to the app.</body></html>";
                byte[] buffer = Encoding.UTF8.GetBytes(responseString);
                response.ContentLength64 = buffer.Length;
                Stream responseOutput = response.OutputStream;
                responseOutput.Write(buffer, 0, buffer.Length);
                responseOutput.Close();
                http.Stop();

                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Error checking.");
                // Checks for errors.
                if (context.Request.QueryString.Get("error") != null)
                {
                    string error = $"Authentication error: {context.Request.QueryString.Get("error")}";
                    Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: {error}.");
                    Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End.");
                    throw new AuthenticationException($"Error returned: {error}", true);
                }
                if (context.Request.QueryString.Get("code") == null || context.Request.QueryString.Get("state") == null)
                {
                    Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Authentication error: Code or State is null.");
                    Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End.");
                    throw new AuthenticationException("Code or State is null.", true);
                }

                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: No errors.");
                // extracts the code
                string code = context.Request.QueryString.Get("code");
                string incomingState = context.Request.QueryString.Get("state");

                // Compares the receieved state to the expected value, to ensure that
                // this app made the request which resulted in authorization.

                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Checking state.");
                if (incomingState != state)
                {
                    Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Authentication error: Code and State differ.");
                    Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End.");
                    throw new AuthenticationException("Code and State differ.", true);
                }

                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: State ok.");
                // Starts the code exchange for refresh token at the token endpoint.
                // FormUrlEncodedContent url-encodes the values (BUG-10).
                using (FormUrlEncodedContent formContent = new FormUrlEncodedContent(new[]
                {
                    new KeyValuePair<string, string>("code", code),
                    new KeyValuePair<string, string>("redirect_uri", redirectUri),
                    new KeyValuePair<string, string>("client_id", clientId),
                    new KeyValuePair<string, string>("code_verifier", codeVerifier),
                    new KeyValuePair<string, string>("client_secret", clientSecret),
                    new KeyValuePair<string, string>("scope", string.Empty),
                    new KeyValuePair<string, string>("grant_type", "authorization_code")
                }))
                {
                    Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Getting refresh token.");
                    using (HttpResponseMessage responseMessage = await YoutubeAuthentication.client.PostAsync(YoutubeAuthentication.tokenEndpoint, formContent).ConfigureAwait(false))
                    {
                        string content = await responseMessage.Content.ReadAsStringAsync().ConfigureAwait(false);
                        if (!responseMessage.IsSuccessStatusCode)
                        {
                            throw new HttpStatusException(responseMessage.ReasonPhrase, (int)responseMessage.StatusCode, content);
                        }

                        //Google does not return a refresh_token on every sign-in.
                        //Keep the stored one instead of crashing or discarding it (BUG-10).
                        bool useCustomCredentials = Settings.Instance.UserSettings.UseCustomYouTubeApiCredentials;
                        string existingRefreshToken = useCustomCredentials ? youtubeAccount.RefreshTokenCustomApiCredentials : youtubeAccount.RefreshToken;
                        string refreshToken = TokenResponseParser.GetRefreshTokenToStore(content, existingRefreshToken);
                        if (string.IsNullOrWhiteSpace(refreshToken))
                        {
                            Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: No refresh token in the response and none stored.");
                            Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End.");
                            throw new AuthenticationException("The sign-in response did not contain a refresh token.", true);
                        }

                        if (useCustomCredentials)
                        {
                            Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Setting custom refresh token.");
                            youtubeAccount.RefreshTokenCustomApiCredentials = refreshToken;
                        }
                        else
                        {
                            Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: Setting default refresh token.");
                            youtubeAccount.RefreshToken = refreshToken;
                        }

                        JsonSerializationContent.JsonSerializer.SerializeYoutubeAccountList();
                    }
                }
                }
            }
            catch (HttpStatusException e)
            {
                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: HttpResponseMessage unexpected status code: {e.StatusCode} {e.Message} with content '{e.Content}'.");
                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End.");
                throw new AuthenticationException($"Error on getting refresh token.", e, true);
            }
            catch (Exception e)
            {
                Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End, Unexpected Exception: {e.ToString()}.");
                throw new AuthenticationException($"Error on getting refresh token.", e, false);
            }

            Tracer.Write($"YoutubeAuthentication.SetRefreshTokenOnYoutubeAccountAsync: End.");
        }

        public static void DeleteRefreshTokenOnYoutubeAccountAsync(YoutubeAccount youtubeAccount)
        {
            Tracer.Write($"YoutubeAuthentication.DeleteRefreshTokenOnYoutubeAccountAsync: Start.");
            if (Settings.Instance.UserSettings.UseCustomYouTubeApiCredentials)
            {
                Tracer.Write($"YoutubeAuthentication.DeleteRefreshTokenOnYoutubeAccountAsync: Deleting custom refresh token.");
                youtubeAccount.RefreshTokenCustomApiCredentials = null;
            }
            else
            {
                Tracer.Write($"YoutubeAuthentication.DeleteRefreshTokenOnYoutubeAccountAsync: Deleting default refresh token.");
                youtubeAccount.RefreshToken = null;
            }

            //without this the cached access token stayed usable for up to its
            //remaining lifetime (about an hour) after signing out (BUG-10)
            HttpHelper.RemoveAccessToken(youtubeAccount);

            Tracer.Write($"YoutubeAuthentication.DeleteRefreshTokenOnYoutubeAccountAsync: End.");
        }

        /// <summary>
        /// Returns URI-safe data with a given input length.
        /// </summary>
        /// <param name="length">Input length (nb. output will be longer)</param>
        /// <returns></returns>
        public static string randomDataBase64url(int length)
        {
            byte[] bytes = RandomNumberGenerator.GetBytes(length);
            return YoutubeAuthentication.base64urlencodeNoPadding(bytes);
        }

        /// <summary>
        /// Returns the SHA256 hash of the input string.
        /// </summary>
        /// <param name="inputStirng"></param>
        /// <returns></returns>
        public static byte[] sha256(string inputString)
        {
            byte[] bytes = SHA256.HashData(Encoding.ASCII.GetBytes(inputString));
            return bytes;
        }

        /// <summary>
        /// Base64url no-padding encodes the given input buffer.
        /// </summary>
        /// <param name="buffer"></param>
        /// <returns></returns>
        public static string base64urlencodeNoPadding(byte[] buffer)
        {
            string base64 = Convert.ToBase64String(buffer);

            // Converts base64 to base64url.
            base64 = base64.Replace("+", "-");
            base64 = base64.Replace("/", "_");
            // Strips padding.
            base64 = base64.Replace("=", "");

            return base64;
        }

        private static int getRandomUnusedPort()
        {
            TcpListener listener = new TcpListener(IPAddress.Loopback, 0);
            listener.Start();
            int port = ((IPEndPoint)listener.LocalEndpoint).Port;
            listener.Stop();
            return port;
        }
    }
}
