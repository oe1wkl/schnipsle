// SPDX-License-Identifier: Apache-2.0
// Safari runs this in the page being shared and hands the extension what it
// returns (NSExtensionJavaScriptPreprocessingFile). It only reads the page.
var SharePage = function () {};
SharePage.prototype = {
  run: function (parameters) {
    parameters.completionFunction({
      title: document.title,
      url: document.URL,
      text: String(window.getSelection() || ""),
    });
  },
  finalize: function () {},
};
var ExtensionPreprocessingJS = new SharePage();
